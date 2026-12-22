//! Preserve PyO3 public call admission before building typed ephemeris requests.

use super::EphemerisHandle;
use pyo3::{
    Borrowed, PyClass,
    impl_::extract_argument::{
        FunctionDescription, KeywordOnlyParameterDescription, NoVarargs, NoVarkeywords,
        extract_argument,
    },
    prelude::*,
    types::{PyDict, PyTuple},
};

pub(super) const FRAME_OPTIONS: &[KeywordOnlyParameterDescription] = &[
    optional("zodiac_type"),
    optional("sidereal_mode"),
    optional("custom_ayanamsa_t0"),
    optional("custom_ayanamsa_ayan_t0"),
    optional("perspective_type"),
    optional("topo"),
];

pub(super) const STAR_OPTIONS: &[KeywordOnlyParameterDescription] = &[
    optional("zodiac_type"),
    optional("sidereal_mode"),
    optional("custom_ayanamsa_t0"),
    optional("custom_ayanamsa_ayan_t0"),
    optional("perspective_type"),
];

pub(super) const HOUSE_OPTIONS: &[KeywordOnlyParameterDescription] = &[
    optional("house_system"),
    optional("zodiac_type"),
    optional("sidereal_mode"),
    optional("custom_ayanamsa_t0"),
    optional("custom_ayanamsa_ayan_t0"),
    optional("perspective_type"),
    optional("topo"),
    optional("context"),
    optional("polar_strategy"),
];

pub(super) fn method(
    name: &'static str,
    positional: &'static [&'static str],
    required: usize,
    keywords: &'static [KeywordOnlyParameterDescription],
) -> FunctionDescription {
    FunctionDescription {
        cls_name: Some(<EphemerisHandle as PyClass>::NAME),
        func_name: name,
        positional_parameter_names: positional,
        positional_only_parameters: 0,
        required_positional_parameters: required,
        keyword_only_parameters: keywords,
    }
}

const fn optional(name: &'static str) -> KeywordOnlyParameterDescription {
    KeywordOnlyParameterDescription {
        name,
        required: false,
    }
}

pub(super) struct Argument<'call> {
    name: &'static str,
    value: Option<Bound<'call, PyAny>>,
}

impl<'call> Argument<'call> {
    pub(super) fn required<'a, T: FromPyObject<'a, 'call>>(&'a self) -> PyResult<T> {
        let value = self
            .value
            .as_ref()
            .expect("PyO3 admitted all required arguments");
        extract_argument::<T, true>(value.as_borrowed(), &mut (), self.name)
    }

    pub(super) fn or<'a, T: FromPyObject<'a, 'call>>(&'a self, default: T) -> PyResult<T> {
        match &self.value {
            Some(value) => extract_argument::<T, true>(value.as_borrowed(), &mut (), self.name),
            None => Ok(default),
        }
    }
}

/// Bind all operands through the same parser used by the pinned PyO3 macro.
pub(super) fn bind<'call, const N: usize>(
    args: &'call Bound<'_, PyTuple>,
    kwargs: Option<&'call Bound<'_, PyDict>>,
    description: FunctionDescription,
) -> PyResult<[Argument<'call>; N]> {
    let positional = description.positional_parameter_names;
    let keywords = description.keyword_only_parameters;
    assert_eq!(
        N,
        positional.len() + keywords.len(),
        "public ephemeris arity"
    );
    let py: Python<'call> = args.py();
    let mut operands = [None; N];
    // SAFETY: args and kwargs are a live tuple and a live dictionary or null.
    // The parsed operands borrow these inputs until they are retained below.
    // Retaining them before conversion keeps their references live even if a
    // user-defined conversion mutates the caller's keyword dictionary.
    unsafe {
        description.extract_arguments_tuple_dict::<NoVarargs, NoVarkeywords>(
            py,
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            &mut operands,
        )?;
    }
    Ok(std::array::from_fn(|index| {
        let name = if index < positional.len() {
            positional[index]
        } else {
            keywords[index - positional.len()].name
        };
        Argument {
            name,
            value: operands[index].map(Borrowed::to_owned),
        }
    }))
}
