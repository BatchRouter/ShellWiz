//! The signs that are no emoji: each with the name it is found by.

/// The name of the group, the sign on its tab and what is in it.
pub const GROUPS: &[(&str, &str, &str)] = &[
    ("Arrows", "←", ARROWS),
    ("Currency", "€", CURRENCY),
    ("Math", "±", MATH),
    ("Quotes and dashes", "“", PUNCTUATION),
    ("Greek", "α", GREEK),
    ("Fractions", "½", FRACTIONS),
    ("Letters with accents", "å", LETTERS),
];

/// A sign, a space and its name, with `|` between two.
const ARROWS: &str = "\
← arrow left|→ arrow right|↑ arrow up|↓ arrow down|↔ arrow left right|\
↕ arrow up down|↖ arrow up left|↗ arrow up right|↘ arrow down right|\
↙ arrow down left|⇐ double arrow left|⇒ double arrow right implies|\
⇑ double arrow up|⇓ double arrow down|⇔ double arrow left right|\
↩ arrow back hooked|↪ arrow forward hooked|↵ arrow return enter|\
↦ arrow from bar maps to";

/// A sign, a space and its name, with `|` between two.
const CURRENCY: &str = "\
€ euro|£ pound sterling|$ dollar|¢ cent|¥ yen yuan|₩ won|₹ rupee indian|₽ ruble|\
₺ lira turkish|₴ hryvnia|₪ shekel|₫ dong|₱ peso|฿ baht|₿ bitcoin|¤ currency";

/// A sign, a space and its name, with `|` between two.
const MATH: &str = "\
± plus minus|× multiply times|÷ divide|− minus|≈ almost equal|≠ not equal|\
≤ less or equal|≥ greater or equal|≡ identical|∞ infinity|√ square root|∑ sum|\
∏ product|∫ integral|∂ partial|∆ delta difference|∇ nabla|∈ element of|\
∉ not element of|⊂ subset|⊃ superset|∪ union|∩ intersection|∅ empty set|∀ for all|\
∃ exists|¬ not|∧ and|∨ or|° degree|‰ per mille|µ micro|· middle dot";

/// A sign, a space and its name, with `|` between two.
const PUNCTUATION: &str = "\
“ quotation mark left double|” quotation mark right double|\
„ quotation mark low double|‘ quotation mark left single|\
’ quotation mark right single apostrophe|‚ quotation mark low single|\
« angle quotation mark left|» angle quotation mark right|\
‹ single angle quotation mark left|› single angle quotation mark right|– en dash|\
— em dash|… ellipsis three dots|• bullet|§ section|¶ paragraph|† dagger|\
‡ double dagger|© copyright|® registered|™ trademark|№ numero number|\
¿ inverted question mark|¡ inverted exclamation mark";

/// A sign, a space and its name, with `|` between two.
const GREEK: &str = "\
α alpha|β beta|γ gamma|δ delta|ε epsilon|ζ zeta|η eta|θ theta|ι iota|κ kappa|\
λ lambda|μ mu|ν nu|ξ xi|ο omicron|π pi|ρ rho|σ sigma|τ tau|υ upsilon|φ phi|χ chi|\
ψ psi|ω omega|Γ capital gamma|Δ capital delta|Θ capital theta|Λ capital lambda|\
Ξ capital xi|Π capital pi|Σ capital sigma|Φ capital phi|Ψ capital psi|\
Ω capital omega ohm";

/// A sign, a space and its name, with `|` between two.
const FRACTIONS: &str = "\
½ one half|⅓ one third|⅔ two thirds|¼ one quarter|¾ three quarters|⅕ one fifth|\
⅖ two fifths|⅗ three fifths|⅘ four fifths|⅙ one sixth|⅚ five sixths|⅛ one eighth|\
⅜ three eighths|⅝ five eighths|⅞ seven eighths|¹ superscript one|\
² superscript two squared|³ superscript three cubed";

/// A sign, a space and its name, with `|` between two.
const LETTERS: &str = "\
å a with ring|ä a with diaeresis|ö o with diaeresis|ü u with diaeresis|ß sharp s|\
é e with acute|è e with grave|ê e with circumflex|ë e with diaeresis|\
à a with grave|â a with circumflex|á a with acute|ç c with cedilla|\
î i with circumflex|ï i with diaeresis|í i with acute|ô o with circumflex|\
ó o with acute|ù u with grave|û u with circumflex|ú u with acute|\
ÿ y with diaeresis|ñ n with tilde|œ ligature oe|æ ligature ae|ą a with ogonek|\
ć c with acute|ę e with ogonek|ł l with stroke|ń n with acute|ś s with acute|\
ź z with acute|ż z with dot above|Å capital a with ring|\
Ä capital a with diaeresis|Ö capital o with diaeresis|Ü capital u with diaeresis|\
ẞ capital sharp s|É capital e with acute|È capital e with grave|\
Ê capital e with circumflex|Ë capital e with diaeresis|À capital a with grave|\
Â capital a with circumflex|Á capital a with acute|Ç capital c with cedilla|\
Î capital i with circumflex|Ï capital i with diaeresis|Í capital i with acute|\
Ô capital o with circumflex|Ó capital o with acute|Ù capital u with grave|\
Û capital u with circumflex|Ú capital u with acute|Ÿ capital y with diaeresis|\
Ñ capital n with tilde|Œ capital ligature oe|Æ capital ligature ae|\
Ą capital a with ogonek|Ć capital c with acute|Ę capital e with ogonek|\
Ł capital l with stroke|Ń capital n with acute|Ś capital s with acute|\
Ź capital z with acute|Ż capital z with dot above";
