"""Compare failures by their module-qualified public exception class."""

from contextlib import contextmanager


def qualified_exception_class(cls: type[BaseException]) -> str:
    """Return the public class name used in oracle failure records."""
    return f"{cls.__module__}.{cls.__qualname__}"


def assert_same_failure(candidate_call, oracle_class: str) -> None:
    """Require the candidate to raise the exact class reported by the oracle."""
    try:
        candidate_call()
    except BaseException as error:
        actual = qualified_exception_class(type(error))
        if actual != oracle_class:
            raise AssertionError(f"expected {oracle_class}, got {actual}") from None
    else:
        raise AssertionError(f"expected {oracle_class}, call returned successfully")


def assert_raises_public(cls: type[BaseException], call) -> None:
    """Require an exact public exception class when no oracle call is needed."""
    assert_same_failure(call, qualified_exception_class(cls))


@contextmanager
def expect_public_failure(test, cls: type[BaseException]):
    """Use unittest diagnostics and require the precise public exception class."""
    with test.assertRaises(cls) as caught:
        yield caught
    test.assertIs(type(caught.exception), cls)
