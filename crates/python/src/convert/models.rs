//! One-pass public Pydantic model conversion for typed native entry points.

use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyList, PyModule, PySet, PyString, PyType};
use serde::{Serialize, de::DeserializeOwned};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

mod field_projection;
mod fields;
mod model_deserializer;

use field_projection::AddressMap;
pub(crate) use field_projection::project;
pub(crate) use model_deserializer::PublicFieldReader;

/// A fixed public field name and its immutable interpreter lookup key.
type ModelAttribute = (&'static str, Py<PyString>);

/// Immutable public keys paired with their native struct-field permutation.
type StructProjection = (&'static [ModelAttribute], Arc<[usize]>);

/// Native Serde field-list identity and its immutable declared-field projection.
/// Length distinguishes pooled static slices with a common starting address.
type ProjectionCache = AddressMap<(usize, usize), Option<Arc<[usize]>>>;

/// One immutable public declaration and its typed conversion field schema.
struct ModelSchema {
    class: Py<PyType>,
    fields: &'static [&'static str],
    attributes: Vec<ModelAttribute>,
    projections: Mutex<ProjectionCache>,
}

/// Fixed canonical owners and their exact type-identity lookup.
struct ModelSchemas {
    declarations: Vec<ModelSchema>,
    by_type: AddressMap<usize, usize>,
    by_name: HashMap<&'static str, usize>,
}

/// Bounded canonical declarations only; no caller model or user type is cached.
static SCHEMAS: PyOnceLock<ModelSchemas> = PyOnceLock::new();

/// Canonical declared fields, including inherited fields. Exact type identity
/// is checked first; public subclasses use the stable intrinsic subtype check.
/// No Pydantic descriptor, annotation evaluator or metaclass hook is executed.
pub(crate) fn declared_fields(
    value: &Bound<'_, PyAny>,
) -> PyResult<Option<&'static [&'static str]>> {
    fields_for_type(&value.get_type())
}

fn fields_for_type(class: &Bound<'_, PyType>) -> PyResult<Option<&'static [&'static str]>> {
    Ok(schema_for_type(class)?.map(|schema| schema.fields))
}

/// Reuse immutable public attribute keys; caller values are still read once per
/// conversion. Keeping the actual keys avoids decoding, hashing and interning a
/// temporary Python string for every nested model field on every public call.
fn declared_attributes(value: &Bound<'_, PyAny>) -> PyResult<Option<&'static [ModelAttribute]>> {
    Ok(schema_for_type(&value.get_type())?.map(|schema| schema.attributes.as_slice()))
}

/// Return the keys for a field-wise snapshot only if they cover every supplied field.
///
/// Callers check exact model identity first. Pydantic's `model_copy(update=...)`
/// can add undeclared fields, including mutable values. In that case the caller
/// must deep-copy the entire model. The declaration also covers unset defaults.
pub(crate) fn snapshot_attributes(
    value: &Bound<'_, PyAny>,
    supplied: &Bound<'_, PySet>,
) -> PyResult<Option<&'static [ModelAttribute]>> {
    let Some(attributes) = declared_attributes(value)? else {
        return Ok(None);
    };
    // The canonical declaration has unique keys. Count matches without
    // allocating another Python set or invoking the model's Python iterator.
    let mut matched = 0;
    for (_, key) in attributes {
        if supplied.contains(key.bind(value.py()))? {
            matched += 1;
        }
    }
    Ok((matched == supplied.len()).then_some(attributes))
}

/// Exact declaration identity permits ordinary stored-field access. Public
/// subclasses retain their own attribute hooks and are never added to the cache.
fn exact_canonical_type(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(model_schemas(value.py())?
        .by_type
        .contains_key(&(value.get_type().as_ptr() as usize)))
}

fn model_schemas(py: Python<'_>) -> PyResult<&'static ModelSchemas> {
    SCHEMAS.get_or_try_init(py, || {
        let declarations = fields::DECLARATIONS
            .iter()
            .map(|(module, name, fields)| {
                Ok(ModelSchema {
                    class: py
                        .import(*module)?
                        .getattr(*name)?
                        .cast_into::<PyType>()?
                        .unbind(),
                    fields,
                    projections: Mutex::new(ProjectionCache::default()),
                    attributes: fields
                        .iter()
                        .map(|name| (*name, PyString::intern(py, name).unbind()))
                        .collect(),
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let mut by_type = AddressMap::default();
        let mut by_name = HashMap::new();
        for (index, schema) in declarations.iter().enumerate() {
            by_type
                .entry(schema.class.bind(py).as_ptr() as usize)
                .or_insert(index);
            // Both named construction and named field projection use the
            // class loaded from the declaration's actual owning module.
            let (_, name, _) = fields::DECLARATIONS[index];
            by_name.insert(name, index);
        }
        Ok::<_, PyErr>(ModelSchemas {
            declarations,
            by_type,
            by_name,
        })
    })
}

fn schema_for_type(class: &Bound<'_, PyType>) -> PyResult<Option<&'static ModelSchema>> {
    let py = class.py();
    let schemas = model_schemas(py)?;
    if let Some(index) = schemas.by_type.get(&(class.as_ptr() as usize)) {
        return Ok(Some(&schemas.declarations[*index]));
    }
    let mut selected: Option<&ModelSchema> = None;
    for schema in &schemas.declarations {
        // SAFETY: all operands are live actual types. PyType_IsSubtype reads the
        // interpreter's type hierarchy without Python subclass-check hooks.
        if unsafe {
            pyo3::ffi::PyType_IsSubtype(class.as_type_ptr(), schema.class.bind(py).as_type_ptr())
        } != 0
            && selected.is_none_or(|previous| unsafe {
                pyo3::ffi::PyType_IsSubtype(
                    schema.class.bind(py).as_type_ptr(),
                    previous.class.bind(py).as_type_ptr(),
                ) != 0
            })
        {
            selected = Some(schema);
        }
    }
    Ok(selected)
}

/// Attribute indices for Serde's positional struct visitor. Every typed field
/// must occur once in the public declaration. Additional public fields are
/// ignored exactly as by Serde's mapping visitor; aliases, absent typed fields
/// and flattened records keep mapping semantics. Only immutable declaration
/// indices are cached; each consumed value is read from the current object.
fn struct_projection(
    value: &Bound<'_, PyAny>,
    fields: &'static [&'static str],
) -> PyResult<Option<StructProjection>> {
    let Some(schema) = schema_for_type(&value.get_type())? else {
        return Ok(None);
    };
    if fields.len() > schema.fields.len() {
        return Ok(None);
    }
    // Serde derives own this static declaration for the process lifetime.
    // Constant pooling may share a declaration prefix, so its length also
    // belongs to the identity. Equal slices still share one permutation.
    let identity = (fields.as_ptr() as usize, fields.len());
    let mut projections = schema.projections.lock().map_err(|_| {
        pyo3::exceptions::PyRuntimeError::new_err("model declaration cache is poisoned")
    })?;
    let indices = projections.entry(identity).or_insert_with(|| {
        let indices = fields
            .iter()
            .map(|field| schema.fields.iter().position(|name| name == field))
            .collect::<Option<Vec<_>>>()?;
        // Duplicate names can arise from aliases. They are not a positional
        // declaration and must retain the existing map visitor instead.
        let unique = indices
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>();
        (unique.len() == indices.len()).then(|| Arc::from(indices))
    });
    Ok(indices
        .clone()
        .map(|indices| (schema.attributes.as_slice(), indices)))
}

/// Borrow a fixed canonical public field schema for result construction.
/// This is declaration metadata only: no descriptor or Python annotation runs.
pub(crate) fn canonical_fields(name: &str) -> Option<&'static [&'static str]> {
    fields::DECLARATIONS
        .iter()
        .find_map(|(module, class, fields)| {
            (*module == "kerykeion.schemas.models" && *class == name).then_some(*fields)
        })
}

/// Immutable public model declarations, shared across calls in one interpreter.
/// Caller model values are never retained here.
static MODELS: PyOnceLock<Py<PyModule>> = PyOnceLock::new();

/// Resolve a public declaration, retaining no caller input or mutable settings.
fn model_class<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    let schemas = model_schemas(py)?;
    if let Some(index) = schemas.by_name.get(name) {
        return Ok(schemas.declarations[*index]
            .class
            .bind(py)
            .clone()
            .into_any());
    }
    MODELS
        .get_or_try_init(py, || {
            py.import("kerykeion.schemas.models").map(Bound::unbind)
        })?
        .bind(py)
        .getattr(name)
}

/// Extract a complete public model into owned Core data once.
///
/// Public declared fields are read directly; Python serializers are never
/// invoked. Nested models, scalars, lists and maps become owned data before the
/// typed Core call. Temporal model fields require their family's explicit typed
/// converter instead of a Python `isoformat` or serialization callback.
pub(crate) fn extract_model<T: DeserializeOwned>(model: &Bound<'_, PyAny>) -> PyResult<T> {
    T::deserialize(model_deserializer::PublicModel::new(model.clone()))
        .map_err(model_deserializer::Error::into_pyerr)
}

/// Read one explicit canonical view directly, without a temporary dictionary.
/// The named declaration chooses only the public fields of that view. Nested
/// values retain the same recursive extraction and validation as `extract_model`.
pub(crate) fn extract_model_as<T: DeserializeOwned>(
    model: &Bound<'_, PyAny>,
    name: &str,
) -> PyResult<T> {
    let schemas = model_schemas(model.py())?;
    let index = schemas.by_name.get(name).ok_or_else(|| {
        pyo3::exceptions::PyTypeError::new_err("unknown canonical model declaration")
    })?;
    T::deserialize(model_deserializer::PublicModel::with_attributes(
        model.clone(),
        schemas.declarations[*index].attributes.as_slice(),
    ))
    .map_err(model_deserializer::Error::into_pyerr)
}

/// Build a canonical public model from a typed Core result.
///
/// Serde field names and values are passed directly to Pydantic, including its
/// normal nested model construction, defaults and field-set tracking. The
/// declaration is selected by the binding, never by user data. Pydantic errors
/// propagate unchanged; this helper adds no fallback or input normalization.
pub(crate) fn validate_model<'py, T: Serialize>(
    py: Python<'py>,
    name: &str,
    value: &T,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = project(py, value)?;
    validate_fields(py, name, &fields)
}

/// Validate already converted fields with the canonical public declaration.
/// This is useful when a Core DTO omits optional fields whose explicit presence
/// forms part of the producing public model's field-set contract.
pub(crate) fn validate_fields<'py>(
    py: Python<'py>,
    name: &str,
    fields: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let class = model_class(py, name)?;
    validate_registered_model(&class, fields)
}

/// Use Pydantic's canonical validator for values that still need admission.
/// The exact registered model is selected by the binding or by the public
/// extension entry point; Python validation failures propagate unchanged.
pub(crate) fn validate_registered_model<'py>(
    class: &Bound<'py, PyAny>,
    fields: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    class.call_method1(pyo3::intern!(class.py(), "model_validate"), (fields,))
}

/// Whether `class` is the installed declaration `module.name`, built and
/// validated by Pydantic alone. A subclass, another class published under the
/// same name, or a replaced constructor or validator can run caller code.
///
/// Only the namespaces of the classes are read, so that a replaced attribute is
/// recognized without running it.
pub(crate) fn is_installed_model(
    class: &Bound<'_, PyAny>,
    module: &str,
    name: &str,
) -> PyResult<bool> {
    let py = class.py();
    let Ok(class) = class.cast::<PyType>() else {
        return Ok(false);
    };
    if class.module()? != module || class.qualname()? != name {
        return Ok(false);
    }
    let base = py.import("pydantic")?.getattr("BaseModel")?;
    let object = py.get_type::<PyAny>();
    for (attribute, owner) in [
        ("model_validate", &base),
        ("__init__", &base),
        ("__new__", object.as_any()),
    ] {
        for ancestor in class.mro() {
            let namespace = ancestor.getattr(pyo3::intern!(py, "__dict__"))?;
            if !namespace.contains(attribute)? {
                continue;
            }
            if !ancestor.is(owner) || !is_library_attribute(&namespace.get_item(attribute)?)? {
                return Ok(false);
            }
            break;
        }
    }
    Ok(true)
}

/// Whether a namespace entry of `BaseModel` or `object` is the library's own.
fn is_library_attribute(entry: &Bound<'_, PyAny>) -> PyResult<bool> {
    let py = entry.py();
    if entry.is_instance_of::<pyo3::types::PyCFunction>() {
        return Ok(true);
    }
    let function = if entry.is_exact_instance(&py.import("builtins")?.getattr("classmethod")?) {
        entry.getattr("__func__")?
    } else {
        entry.clone()
    };
    Ok(function.get_type().name()? == "function"
        && function.getattr("__module__")?.eq("pydantic.main")?)
}

/// The same rule for one of the output models that results are built with.
pub(crate) fn is_installed_output(py: Python<'_>, name: &str) -> PyResult<bool> {
    is_installed_model(&model_class(py, name)?, "kerykeion.schemas.models", name)
}

/// Validates a list of records with one public model.
///
/// The model is looked up for the first record, so an empty list reads nothing.
/// The method of the installed declaration is then reused. Another declaration
/// can change itself while it validates, so it is looked up for every record.
pub(crate) struct ModelValidator<'py> {
    py: Python<'py>,
    name: &'static str,
    /// Method of the installed model, once the first record was requested.
    installed: std::cell::OnceCell<Option<Bound<'py, PyAny>>>,
}

impl<'py> ModelValidator<'py> {
    pub(crate) fn new(py: Python<'py>, name: &'static str) -> Self {
        Self {
            py,
            name,
            installed: std::cell::OnceCell::new(),
        }
    }

    /// Validate already converted fields with the canonical declaration.
    pub(crate) fn validate(&self, fields: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let installed = match self.installed.get() {
            Some(installed) => installed,
            None => {
                let method = if is_installed_output(self.py, self.name)? {
                    let class = model_class(self.py, self.name)?;
                    Some(class.getattr(pyo3::intern!(self.py, "model_validate"))?)
                } else {
                    None
                };
                self.installed.get_or_init(|| method)
            }
        };
        match installed {
            Some(method) => method.call1((fields,)),
            None => validate_fields(self.py, self.name, fields),
        }
    }

    /// Convert and validate every record in its native order.
    pub(crate) fn list<'value, T: Serialize + 'value>(
        &self,
        values: impl IntoIterator<Item = &'value T>,
    ) -> PyResult<Bound<'py, PyList>> {
        let models = values
            .into_iter()
            .map(|value| self.validate(&project(self.py, value)?))
            .collect::<PyResult<Vec<_>>>()?;
        PyList::new(self.py, models)
    }
}

/// Construct a public model from already typed public field objects.
///
/// Nested values must already be public models of the declared types. Explicit
/// `fields_set` preserves an existing public model's field-set contract;
/// otherwise Pydantic records exactly the provided keys. This path deliberately
/// skips validators and is only for Core-validated output, never raw input.
pub(crate) fn construct_model<'py>(
    py: Python<'py>,
    name: &str,
    fields: &Bound<'py, PyDict>,
    fields_set: Option<&[&str]>,
) -> PyResult<Bound<'py, PyAny>> {
    let class = model_class(py, name)?;
    construct_registered_model(&class, fields, fields_set)
}

/// Assemble only Core-validated output whose nested public objects and field
/// presence have already been checked. Use `validate_registered_model` for
/// input that still needs validation. Both paths use the canonical Pydantic
/// declaration selected by the caller.
pub(crate) fn construct_registered_model<'py>(
    class: &Bound<'py, PyAny>,
    fields: &Bound<'py, PyDict>,
    fields_set: Option<&[&str]>,
) -> PyResult<Bound<'py, PyAny>> {
    let Some(names) = fields_set else {
        return class.call_method("model_construct", (), Some(fields));
    };
    let options = fields.copy()?;
    options.set_item("_fields_set", PySet::new(class.py(), names)?)?;
    class.call_method("model_construct", (), Some(&options))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn public_field_schemas_match_canonical_model_declarations() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let root = py
                .import("pydantic")
                .unwrap()
                .getattr("BaseModel")
                .unwrap()
                .cast_into::<PyType>()
                .unwrap();
            for (module, name, _) in fields::DECLARATIONS {
                let class = py
                    .import(*module)
                    .unwrap()
                    .getattr(*name)
                    .unwrap()
                    .cast_into::<PyType>()
                    .unwrap();
                // SAFETY: both are live actual types; this intrinsic MRO test
                // does not invoke Python subclass hooks.
                if unsafe { pyo3::ffi::PyType_IsSubtype(class.as_type_ptr(), root.as_type_ptr()) }
                    == 0
                {
                    continue;
                }
                let expected = class
                    .getattr("model_fields")
                    .unwrap()
                    .cast_into::<PyDict>()
                    .unwrap()
                    .keys()
                    .extract::<Vec<String>>()
                    .unwrap();
                assert_eq!(
                    fields_for_type(&class).unwrap().unwrap(),
                    expected.as_slice(),
                    "{module}.{name}"
                );
                assert!(
                    model_class(py, name).unwrap().is(class.as_any()),
                    "{module}.{name} must resolve by its registered declaration"
                );
            }
        });
    }

    #[test]
    fn positional_extraction_uses_native_order_and_current_public_values() {
        #[derive(Debug, serde::Deserialize, PartialEq)]
        struct Position {
            distance: f64,
            altitude: f64,
            azimuth: f64,
        }
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let model = validate_model(
                py,
                "MoonPhaseSunPositionModel",
                &json!({"altitude": 12.5, "azimuth": 90.0, "distance": 1.0}),
            )
            .unwrap();
            model.setattr("altitude", -4.5).unwrap();
            let before = model.getattr("model_fields_set").unwrap();
            assert_eq!(
                extract_model::<Position>(&model).unwrap(),
                Position {
                    distance: 1.0,
                    altitude: -4.5,
                    azimuth: 90.0
                }
            );
            assert!(
                before
                    .eq(model.getattr("model_fields_set").unwrap())
                    .unwrap()
            );
            // A typed failure still comes from the original field deserializer.
            model.setattr("azimuth", "invalid").unwrap();
            assert!(extract_model::<Position>(&model).is_err());
            // A typed subset ignores unrelated public fields, just as Serde's
            // map visitor does, even when an ignored field was mutated invalidly.
            #[derive(serde::Deserialize)]
            struct Elevation {
                altitude: f64,
            }
            assert_eq!(extract_model::<Elevation>(&model).unwrap().altitude, -4.5);
            model.setattr("altitude", 8.25).unwrap();
            assert_eq!(extract_model::<Elevation>(&model).unwrap().altitude, 8.25);
            // Duplicate aliases cannot form a positional declaration.
            assert!(
                struct_projection(&model, &["altitude", "altitude", "distance"])
                    .unwrap()
                    .is_none()
            );
        });
    }

    #[test]
    fn canonical_reads_stay_live_and_subclass_attribute_hooks_are_preserved() {
        use pyo3::types::{PyCFunction, PyTuple};
        use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let fields = pythonize::pythonize(
                py,
                &json!({
                    "altitude": 1.0, "azimuth": 90.0, "distance": 2.0
                }),
            )
            .unwrap();
            let canonical = validate_fields(py, "MoonPhaseSunPositionModel", &fields).unwrap();
            assert!(exact_canonical_type(&canonical).unwrap());
            canonical.setattr("altitude", -4.5).unwrap();
            assert_eq!(
                extract_model::<Value>(&canonical).unwrap()["altitude"],
                json!(-4.5)
            );
            canonical.delattr("altitude").unwrap();
            let actual = extract_model::<Value>(&canonical).unwrap_err();
            let ordinary = canonical.getattr("altitude").unwrap_err();
            assert!(actual.get_type(py).is(ordinary.get_type(py)));
            assert!(
                actual
                    .value(py)
                    .getattr("args")
                    .unwrap()
                    .eq(ordinary.value(py).getattr("args").unwrap())
                    .unwrap()
            );

            let builtins = py.import("builtins").unwrap();
            // The public dynamic-model factory supplies its own namespace;
            // native test entry has no enclosing Python class-definition frame.
            let options = PyDict::new(py);
            options.set_item("__module__", "boundary_tests").unwrap();
            options
                .set_item(
                    "__base__",
                    model_class(py, "MoonPhaseSunPositionModel").unwrap(),
                )
                .unwrap();
            let subclass = py
                .import("pydantic")
                .unwrap()
                .getattr("create_model")
                .unwrap()
                .call(("PublicPositionSubclass",), Some(&options))
                .unwrap();
            let model = subclass
                .call((), Some(fields.cast::<PyDict>().unwrap()))
                .unwrap();
            assert!(!exact_canonical_type(&model).unwrap());
            let observed = Arc::new(AtomicI64::new(42));
            let calls = Arc::new(AtomicUsize::new(0));
            let (current, count, original) = (
                Arc::clone(&observed),
                Arc::clone(&calls),
                model.clone().unbind(),
            );
            let getter = PyCFunction::new_closure(
                py,
                None,
                None,
                move |args: &Bound<'_, PyTuple>,
                      _: Option<&Bound<'_, PyDict>>|
                      -> PyResult<Py<PyAny>> {
                    let py = args.py();
                    let name = args.get_item(args.len() - 1)?.cast_into::<PyString>()?;
                    if name.to_str()? == "altitude" {
                        count.fetch_add(1, Ordering::Relaxed);
                        return Ok((current.load(Ordering::Relaxed) as f64)
                            .into_pyobject(py)?
                            .into_any()
                            .unbind());
                    }
                    // The fixture changes one public getter only; all other
                    // declared fields retain ordinary object lookup.
                    unsafe {
                        Bound::from_owned_ptr_or_err(
                            py,
                            pyo3::ffi::PyObject_GenericGetAttr(
                                original.bind(py).as_ptr(),
                                name.as_ptr(),
                            ),
                        )
                    }
                    .map(Bound::unbind)
                },
            )
            .unwrap();
            subclass
                .setattr(
                    "__getattribute__",
                    builtins
                        .getattr("staticmethod")
                        .unwrap()
                        .call1((getter,))
                        .unwrap(),
                )
                .unwrap();
            assert_eq!(
                extract_model::<Value>(&model).unwrap()["altitude"],
                json!(42.0)
            );
            observed.store(43, Ordering::Relaxed);
            assert_eq!(
                extract_model::<Value>(&model).unwrap()["altitude"],
                json!(43.0)
            );
            assert_eq!(calls.load(Ordering::Relaxed), 2);
            // Break the fixture's captured instance/class cycle explicitly.
            subclass.delattr("__getattribute__").unwrap();
        });
    }

    #[test]
    fn conversion_reads_current_nested_public_fields() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let model = validate_model(
                py,
                "MoonPhaseVisibilityModel",
                &json!({
                    "visible_hours": 3.5,
                    "viewing_conditions": {
                        "phase_quality": "clear",
                        "recommended_equipment": {"filters": "none"}
                    }
                }),
            )
            .unwrap();
            model.setattr("visible_hours", 4.25).unwrap();
            model
                .getattr("viewing_conditions")
                .unwrap()
                .getattr("recommended_equipment")
                .unwrap()
                .setattr("filters", "blue")
                .unwrap();
            let fields: Value = extract_model(&model).unwrap();
            assert_eq!(fields["visible_hours"], json!(4.25));
            assert_eq!(
                fields["viewing_conditions"]["recommended_equipment"]["filters"],
                "blue"
            );
            assert_eq!(
                fields["viewing_conditions"]["recommended_equipment"]["telescope"],
                Value::Null
            );
        });
    }

    #[test]
    fn construction_preserves_canonical_type_defaults_and_field_set() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let fields = PyDict::new(py);
            fields.set_item("altitude", 12.5).unwrap();
            let validated =
                validate_fields(py, "MoonPhaseSunPositionModel", fields.as_any()).unwrap();
            let original = fields.copy().unwrap();
            for fields_set in [None, Some(["altitude"].as_slice())] {
                let constructed =
                    construct_model(py, "MoonPhaseSunPositionModel", &fields, fields_set).unwrap();
                assert!(constructed.get_type().is(validated.get_type()));
                assert!(constructed.eq(&validated).unwrap());
                assert!(
                    constructed
                        .getattr("model_fields_set")
                        .unwrap()
                        .eq(validated.getattr("model_fields_set").unwrap())
                        .unwrap()
                );
                assert!(constructed.getattr("distance").unwrap().is_none());
                // Neither Pydantic's kwargs consumption nor our explicit field
                // set may alter the caller's reusable boundary dictionary.
                assert!(fields.eq(&original).unwrap());
                assert!(!fields.contains("_fields_set").unwrap());
            }
            let empty = validate_model(py, "MoonPhaseSunPositionModel", &json!({})).unwrap();
            assert_eq!(empty.getattr("model_fields_set").unwrap().len().unwrap(), 0);
        });
    }

    #[test]
    fn validation_keeps_canonical_errors_and_input_data() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let error = validate_model(
                py,
                "MoonPhaseZodiacModel",
                &json!({
                    "sun_sign": "invalid", "moon_sign": "Ari"
                }),
            )
            .unwrap_err();
            assert!(
                error
                    .value(py)
                    .is_instance(
                        &py.import("pydantic")
                            .unwrap()
                            .getattr("ValidationError")
                            .unwrap()
                    )
                    .unwrap()
            );
            let first = error
                .value(py)
                .call_method0("errors")
                .unwrap()
                .get_item(0)
                .unwrap();
            assert_eq!(
                first.get_item("type").unwrap().extract::<String>().unwrap(),
                "literal_error"
            );
            assert_eq!(
                first
                    .get_item("input")
                    .unwrap()
                    .extract::<String>()
                    .unwrap(),
                "invalid"
            );
        });
    }

    #[test]
    fn typed_constructor_matches_public_validation_for_values_and_errors() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            for (name, input) in [
                ("MoonPhaseSunPositionModel", json!({"altitude": 12.5})),
                (
                    "LunarPhaseModel",
                    json!({"degrees_between_s_m": 45.0, "moon_phase": 4,
                                           "moon_emoji": "🌒", "moon_phase_name": "Waxing Crescent"}),
                ),
                (
                    "MoonPhaseZodiacModel",
                    json!({"sun_sign": "invalid", "moon_sign": "Ari"}),
                ),
            ] {
                let fields = pythonize::pythonize(py, &input).unwrap();
                let expected = model_class(py, name)
                    .unwrap()
                    .call_method1("model_validate", (&fields,));
                let actual = validate_fields(py, name, &fields);
                match (expected, actual) {
                    (Ok(expected), Ok(actual)) => {
                        assert!(actual.get_type().is(expected.get_type()));
                        assert!(actual.eq(&expected).unwrap());
                        assert!(
                            actual
                                .getattr("model_fields_set")
                                .unwrap()
                                .eq(expected.getattr("model_fields_set").unwrap())
                                .unwrap()
                        );
                        assert!(
                            actual
                                .call_method0("model_dump_json")
                                .unwrap()
                                .eq(expected.call_method0("model_dump_json").unwrap())
                                .unwrap()
                        );
                    }
                    (Err(expected), Err(actual)) => {
                        assert!(actual.get_type(py).is(expected.get_type(py)));
                        assert!(
                            actual
                                .value(py)
                                .call_method0("errors")
                                .unwrap()
                                .eq(expected.value(py).call_method0("errors").unwrap())
                                .unwrap()
                        );
                    }
                    _ => panic!("typed constructor changed public validation outcome"),
                }
            }
        });
    }
}
