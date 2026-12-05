import pytest

from corpus_runner import cases, run_case, skips

SKIPS = skips()


@pytest.mark.parametrize("case", cases(), ids=lambda p: p.name)
def test_case(case):
    status, messages = run_case(case)
    if case.name in SKIPS:
        # ADR-005 2.5: a skipped case must still fail, so a fix is noticed.
        assert status != "pass", f"{case.name} is listed in tests/skips.gram but passes: remove the skip"
        pytest.skip(SKIPS[case.name])
    assert status == "pass", "\n".join(messages)


def test_the_corpus_is_found():
    assert len(cases()) > 90
