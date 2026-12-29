use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

const LAST_SINGLE_UNIT: char = '\u{ffff}';

pub(super) fn is_letter(c: char) -> bool {
    c <= LAST_SINGLE_UNIT && c.general_category_group() == GeneralCategoryGroup::Letter
}

pub(super) fn is_digit(c: char) -> bool {
    c <= LAST_SINGLE_UNIT && c.general_category() == GeneralCategory::DecimalNumber
}

pub(super) fn is_letter_or_digit(c: char) -> bool {
    is_letter(c) || is_digit(c)
}

pub(super) fn is_upper(c: char) -> bool {
    c <= LAST_SINGLE_UNIT && c.general_category() == GeneralCategory::UppercaseLetter
}

pub(super) fn is_lower(c: char) -> bool {
    c <= LAST_SINGLE_UNIT && c.general_category() == GeneralCategory::LowercaseLetter
}

pub(super) fn is_punctuation(c: char) -> bool {
    c <= LAST_SINGLE_UNIT && c.general_category_group() == GeneralCategoryGroup::Punctuation
}
