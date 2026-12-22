"""Account for typed input conversion in the legacy Lib angular comparisons."""

from decimal import Decimal
import struct

from failures import expect_public_failure, qualified_exception_class


def check_typed_lib_scalar(test, operation, value, reference_class):
    """Check conversion-sensitive inputs against their declared binary64 form."""
    return check_typed_lib_pair(test, operation, (value,), reference_class)


def check_typed_lib_pair(test, operation, operands, reference_class):
    """Check exceptional scalar admission and leave ordinary numeric bits exact."""
    if any(type(value) in (str, complex, type(None)) for value in operands):
        test.assertEqual(reference_class, qualified_exception_class(TypeError))
        with expect_public_failure(test, TypeError):
            operation(*operands)
        return True

    # The typed compatibility contract specifies typed conversion at entry. Legacy Decimal operators and
    # arbitrary-precision integer arithmetic beyond i64 are outside that API.
    special = any(isinstance(value, Decimal) or
                  type(value) is int and not -(1 << 63) <= value < (1 << 63)
                  for value in operands)
    if not special:
        return False
    try:
        converted = tuple(float(value) for value in operands)
    except OverflowError:
        with expect_public_failure(test, OverflowError):
            operation(*operands)
    else:
        actual = operation(*operands)
        test.assertIs(type(actual), float)
        test.assertTrue(struct.pack(">d", actual) == struct.pack(">d", operation(*converted)),
                        "typed conversion changed the selected operation")
    return True
