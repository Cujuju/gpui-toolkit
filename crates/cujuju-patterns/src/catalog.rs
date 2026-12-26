//! Match types, lessons and connections from the pinned workshop.
use serde::{Deserialize, Serialize};

macro_rules! catalog {
    ($name:ident { $($id:ident: ($key:literal, $category:literal, $label:literal, $source:literal, $hint:literal)),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all="lowercase")]
        pub enum $name { $($id),* }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$id),*];
            pub fn key(self) -> &'static str {match self {$(Self::$id => $key),*}}
            pub fn category(self) -> &'static str {match self {$(Self::$id => $category),*}}
            pub fn label(self) -> &'static str {match self {$(Self::$id => $label),*}}
            pub fn source(self) -> &'static str {match self {$(Self::$id => $source),*}}
            pub fn hint(self) -> &'static str {match self {$(Self::$id => $hint),*}}
        }
    }
}
catalog! { Kind {
    Fixed: ("fixed", "Text", "Exact text", "", "Match this phrase as written. \\s+ between words accepts one or more spaces or line breaks."),
    List: ("list", "Text", "One of these", "", "The vertical bar | means “or”. (?:…) keeps the choices together without saving a capture."),
    Except: ("except", "Text", "Anything except", "", "Reject the listed words at this position, then read one word."),
    Word: ("word", "Text", "Any word", "[\\p{L}\\p{N}]+", "[\\p{L}\\p{N}]+ accepts one or more letters or digits. It stops at spaces and punctuation."),
    Words: ("words", "Text", "Any phrase", "\\S+(?:\\s+\\S+)*", "\\S+ reads one word. The repeated group allows more words after it."),
    Starts: ("starts", "Text", "Word starts with", "", "Match the beginning of a word, then allow more letters or digits."),
    Ends: ("ends", "Text", "Word ends with", "", "Allow any beginning but require this ending."),
    Contains: ("contains", "Text", "Word contains", "", "Look for these characters anywhere inside one word."),
    Letters: ("letters", "Text", "Letters with length", "", "Choose how many letters to accept. Braces set the minimum and maximum."),
    Upper: ("upper", "Text", "Uppercase", "(?-i:\\p{Lu}+)", "Turn off case folding inside this block and require uppercase letters."),
    Lower: ("lower", "Text", "Lowercase", "(?-i:\\p{Ll}+)", "Match lowercase letters even if other blocks ignore case."),
    Chars: ("chars", "Text", "Custom characters", "", "Use a character set. Ranges such as A-Z, 0-9 and a trailing hyphen work here."),
    Unicode: ("unicode", "Text", "Unicode letters", "\\p{L}+", "Match letters across writing systems with the Unicode Letter property."),
    Emoji: ("emoji", "Text", "Emoji", "(?:\\p{Regional_Indicator}{2}|\\p{Extended_Pictographic}[\\uFE0F\\p{Emoji_Modifier}]*(?:\\u200D\\p{Extended_Pictographic}[\\uFE0F\\p{Emoji_Modifier}]*)*)", "Match pictographs, common joined emoji and flags."),
    Number: ("number", "Numbers and money", "Number", "\\d+(?!\\d)", "\\d+ accepts one or more digits. Choose a length below to limit the number."),
    Decimal: ("decimal", "Numbers and money", "Decimal", "\\d+\\.\\d+", "A literal decimal point separates two runs of digits."),
    Signed: ("signed", "Numbers and money", "Signed number", "[+-]?\\d+(?:\\.\\d+)?", "A plus or minus sign is optional."),
    Percent: ("percent", "Numbers and money", "Percentage", "\\d+(?:\\.\\d+)?\\s*%", "Allow a decimal and spaces before the percent sign."),
    Thousands: ("thousands", "Numbers and money", "Thousands", "\\d{1,3}(?:,\\d{3})+(?:\\.\\d+)?", "Require groups of three digits after a comma."),
    Price: ("price", "Numbers and money", "Price", "\\$\\d+(?:\\.\\d{2})?(?!\\d|\\.\\d)", "\\$ finds a dollar sign and \\d+ reads the digits. The cents are optional."),
    Money: ("money", "Numbers and money", "Money", "(?:[$€£¥]|USD|CAD|GBP|EUR|JPY|AUD)\\s*(?:\\d{1,3}(?:,\\d{3})+|\\d+)(?:\\.\\d{2})?(?![\\d,]|\\.\\d)", "Accept common currency symbols or codes, comma grouping and optional cents."),
    Currency: ("currency", "Numbers and money", "Currency code", "(?:USD|CAD|GBP|EUR|JPY|AUD|CNY|INR|CHF)", "Choose a common three-letter currency code."),
    Date: ("date", "Time and dates", "Date", "\\d{4}-\\d{2}-\\d{2}", "Match a year, month and day in the form 2026-12-16. This checks the format only."),
    Localdate: ("localdate", "Time and dates", "Numeric date", "\\d{1,2}[-/.]\\d{1,2}[-/.]\\d{2,4}", "Day or month first. Checks the shape of the date."),
    Written: ("written", "Time and dates", "Written month", "(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|Jul(?:y)?|Aug(?:ust)?|Sep(?:tember)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)\\s+\\d{1,2}(?:,?\\s+\\d{4})?", "English month, day and optional year."),
    Time12: ("time12", "Time and dates", "12-hour time", "(?:0?[1-9]|1[0-2]):[0-5]\\d\\s*[ap]m", "Require an hour, minutes and AM or PM."),
    Time24: ("time24", "Time and dates", "24-hour time", "(?:[01]?\\d|2[0-3]):[0-5]\\d(?::[0-5]\\d)?", "Seconds are optional."),
    Duration: ("duration", "Time and dates", "Duration", "\\d+(?:\\.\\d+)?\\s*(?:milliseconds?|ms|seconds?|secs?|s|minutes?|mins?|m|hours?|hrs?|h|days?|d)\\b", "A quantity and a time unit, such as 15 mins or 2h."),
    Zone: ("zone", "Time and dates", "Time zone", "(?:(?:UTC|GMT)(?:[+-]\\d{1,2}(?::\\d{2})?)?|[ECMP][SD]T|[A-Za-z]+\\/[A-Za-z_]+)", "Common North American zones, UTC offsets or region/city forms."),
    Email: ("email", "Internet", "Email", "[\\w.+-]+@(?:[a-z\\d](?:[a-z\\d-]*[a-z\\d])?\\.)+[a-z]{2,}", "A common email format, including addresses with a plus tag."),
    Domain: ("domain", "Internet", "Domain", "(?:[a-z\\d](?:[a-z\\d-]*[a-z\\d])?\\.)+[a-z]{2,}", "One or more domain labels and a letter suffix."),
    Ip: ("ip", "Internet", "IPv4", "(?:25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)(?:\\.(?:25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)){3}", "Four numbers from 0 to 255 separated by dots."),
    Url: ("url", "Internet", "Link", "https?:\\/\\/\\S+", "The s? makes the s in https optional. \\S+ reads until a space."),
    Path: ("path", "Internet", "URL path", "\\/[^\\s?#]*", "Read a path up to a space, query or fragment."),
    Mention: ("mention", "Discord", "User mention", "<@!?\\d{17,20}>", "A Discord user token in the original message text."),
    Channel: ("channel", "Discord", "Channel mention", "<#\\d{17,20}>", "A Discord channel token starts with a hash."),
    Role: ("role", "Discord", "Role mention", "<@&\\d{17,20}>", "A Discord role token contains an ampersand."),
    Invite: ("invite", "Discord", "Server invite", "(?:https?:\\/\\/)?(?:discord\\.gg|discord\\.com\\/invite)\\/[\\w-]+", "Accept a Discord invite code with or without the URL scheme."),
    Emote: ("emote", "Discord", "Custom emoji", "<a?:[\\w]+:\\d{17,20}>", "The optional a also matches animated Discord emoji."),
    Timestamp: ("timestamp", "Discord", "Discord timestamp", "<t:-?\\d+(?::[tTdDfFR])?>", "A Unix timestamp with an optional display format."),
    Version: ("version", "Software and IDs", "Version", "v?\\d+\\.\\d+\\.\\d+(?:[-+][\\w.-]+)?", "Three components with an optional prefix and suffix."),
    Commit: ("commit", "Software and IDs", "Commit hash", "[a-fA-F\\d]{7,40}", "A short or full hexadecimal Git hash."),
    Issue: ("issue", "Software and IDs", "Issue number", "#\\d+", "A hash followed by an issue number."),
    Order: ("order", "Software and IDs", "Order ID", "(?:ORD[- ]?|Order\\s*#?)\\d+", "Common order prefixes followed by digits."),
    Sku: ("sku", "Software and IDs", "SKU", "[A-Za-z]{2,}[-_]\\w+(?:[-_]\\w+)*", "A product code with a letter prefix and separated components."),
    Uuid: ("uuid", "Software and IDs", "UUID", "[\\da-fA-F]{8}(?:-[\\da-fA-F]{4}){3}-[\\da-fA-F]{12}", "Five hexadecimal groups separated by hyphens."),
    Tracking: ("tracking", "Software and IDs", "Tracking number", "(?:1Z[\\dA-Za-z]{16}|\\d{12,22})", "Common 1Z or numeric shipment identifiers."),
    Quoted: ("quoted", "Formatting", "Quoted text", "(?:\"[^\"]*\"|“[^”]*”|\\x27[^\\x27]*\\x27)", "Match a pair of quotes and the text inside."),
    Brackets: ("brackets", "Formatting", "Parentheses", "\\([^()]*\\)", "One pair of parentheses, without nested pairs."),
    Hashtag: ("hashtag", "Formatting", "Hashtag", "#[\\p{L}\\p{N}_]+", "A hash followed by letters, numbers or underscores."),
    Multi: ("multi", "Formatting", "Multiline text", "[\\s\\S]+", "Read across line breaks. Use shortest match to stop at the first following block."),
    Reuse: ("reuse", "References", "Same as earlier", "", "A backreference repeats the text saved by a previous capture."),
    Group: ("group", "References", "Group", "", "Each piece keeps its matching rule. Ungroup to edit those rules individually."),
}}
catalog! { Link {
    Space: ("space", "Connection", "Any whitespace", "\\s+", "One or more spaces, tabs or line breaks."),
    One: ("one", "Connection", "Exactly one space", "\\x20", "One ordinary space."),
    None: ("none", "Connection", "Touching", "", "Nothing between the blocks."),
    Optional: ("optional", "Connection", "Optional space", "\\x20?", "Zero or one ordinary space."),
    Any: ("any", "Connection", "Anything", "[\\s\\S]*?", "Allow any text, even across lines."),
    Near: ("near", "Connection", "Up to N words", "", "Set a maximum distance measured in words."),
    Line: ("line", "Connection", "Same line", "[^\\r\\n]*?", "Allow anything except a new line."),
    Either: ("either", "Connection", "Either order", "\\s+", "Try both orders of this pair with whitespace in between."),
    Newline: ("newline", "Connection", "Line breaks", "(?:\\r?\\n)+", "Require one or more line breaks."),
    Punct: ("punct", "Connection", "Optional punctuation", "\\s*[,.;:!?-]?\\s*", "Allow one punctuation mark and optional whitespace."),
}}
