from __future__ import annotations

from utils.records.tags import find_numeric_only_tags, normalize_tag_name, parse_tag_string


def test_tag_names_keep_kazakh_letters_and_yo() -> None:
    assert normalize_tag_name("#Қаржы") == "қаржы"
    assert normalize_tag_name("ӘжеҒҢӨҰҮҺІ") == "әжеғңөұүһі"
    assert normalize_tag_name("Ёлка") == "ёлка"


def test_tag_names_still_drop_noise_and_numeric_only_values() -> None:
    assert normalize_tag_name("12-34") == ""
    assert normalize_tag_name("food!") == "food"
    assert parse_tag_string("қаржы, 123; Еда") == ("қаржы", "еда")
    assert find_numeric_only_tags("қ1, 42") == ("42",)
