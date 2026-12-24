//! Answers for sums and conversions typed into the search field.
//!
//! The parser is adapted from WinRust, https://github.com/HuhDept/WinRust,
//! Copyright (c) 2026 Lemxy, MIT OR Apache-2.0. The license text is in
//! `notices/WinRust-LICENSE.txt`.

/// Longer text is not a sum, and the limit also bounds the work per key press.
const LONGEST: usize = 200;
/// A wall of brackets must not overflow the stack.
const DEEPEST: u32 = 60;

/// The answer to `text`, or `None` when it is not a sum or a conversion.
pub fn answer(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('=').trim_end().to_lowercase();
    if text.chars().count() > LONGEST || !text.chars().any(|c| c.is_ascii_digit() || c == 'π') {
        return None;
    }
    convert(&text).or_else(|| {
        if looks_like_a_name(&text) {
            return None;
        }
        evaluate(&text).map(|value| show(value, 15))
    })
}

/// A number alone, a date or a phone number is a search, not a sum.
fn looks_like_a_name(text: &str) -> bool {
    let digits = |c: char| c.is_ascii_digit() || " .,".contains(c);
    let plain = text.trim_start_matches(['-', '+']).chars().all(digits);
    let parts: Vec<&str> = text.split(['-', '/']).collect();
    let numbers = parts
        .iter()
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    let date = numbers && parts.len() == 3 && parts.iter().any(|part| part.len() == 4);
    let phone = text.starts_with(['0', '+'])
        && text.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
        && text.chars().all(|c| digits(c) || "-+()".contains(c))
        && !text.contains(['.', ',']);
    plain || date || phone
}

/// `None` when the text is not a sum, or has no finite result. Angles are in
/// degrees.
fn evaluate(text: &str) -> Option<f64> {
    let text = decimal_points(text)?
        .replace("% of ", "%*")
        .replace(['×', '·'], "*")
        .replace('÷', "/")
        .replace('−', "-");
    let mut parser = Parser {
        text: text.chars().filter(|c| !c.is_whitespace()).collect(),
        at: 0,
        depth: 0,
    };
    let value = parser.sum()?;
    (parser.at == parser.text.len() && value.is_finite()).then_some(value)
}

/// Turns `1,5` and `1,234,567.8` into numbers that can be read. `1,234` can
/// mean two things, so it has no answer instead of a wrong one.
fn decimal_points(text: &str) -> Option<String> {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (before, from) = rest.split_at(start);
        let end = from
            .find(|c: char| !c.is_ascii_digit() && !",.".contains(c))
            .unwrap_or(from.len());
        let (number, after) = from.split_at(end);
        result.push_str(before);
        let commas = number.matches(',').count();
        let groups = number.split('.').next().unwrap_or(number);
        let grouped = groups.split(',').skip(1).all(|part| part.len() == 3);
        match commas {
            0 => result.push_str(number),
            1 if !number.contains('.') => {
                if grouped && !number.starts_with('0') {
                    return None;
                }
                result.push_str(&number.replace(',', "."));
            }
            _ if grouped => result.push_str(&number.replace(',', "")),
            _ => return None,
        }
        rest = after;
    }
    result.push_str(rest);
    Some(result)
}

type Function = fn(f64) -> f64;

struct Parser {
    text: Vec<char>,
    at: usize,
    depth: u32,
}

impl Parser {
    fn eat(&mut self, word: &str) -> bool {
        let count = word.chars().count();
        let hit = self
            .text
            .get(self.at..self.at + count)
            .is_some_and(|next| next.iter().copied().eq(word.chars()));
        if hit {
            self.at += count;
        }
        hit
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            let sign = if self.eat("+") {
                1.
            } else if self.eat("-") {
                -1.
            } else {
                return Some(value);
            };
            let start = self.at;
            let mut next = self.product()?;
            // `80 + 15%` adds 15 % of 80, as people expect from a calculator.
            if let Some(('%', digits)) =
                self.text[start..self.at].split_last().map(|(l, r)| (*l, r))
                && digits.iter().all(|c| c.is_ascii_digit() || *c == '.')
            {
                next *= value;
            }
            value += sign * next;
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.signed()?;
        loop {
            if self.eat("*") {
                value *= self.signed()?;
            } else if self.eat("/") {
                value /= self.signed()?;
            } else if self.eat("mod") {
                value %= self.signed()?;
            } else {
                return Some(value);
            }
        }
    }

    fn signed(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let value = if self.eat("-") {
            -self.signed()?
        } else if self.eat("+") {
            self.signed()?
        } else {
            self.power()?
        };
        self.depth -= 1;
        Some(value)
    }

    fn power(&mut self) -> Option<f64> {
        let mut value = self.atom()?;
        loop {
            if self.eat("%") {
                value /= 100.;
            } else if self.eat("!") {
                if value.fract() != 0. || !(0. ..=170.).contains(&value) {
                    return None;
                }
                value = (1..=value as u32).map(f64::from).product();
            } else {
                break;
            }
        }
        if self.eat("^") || self.eat("**") {
            value = value.powf(self.signed()?);
        }
        Some(value)
    }

    /// Brackets end the argument: in `sin(30)^2` the power belongs to the sine.
    fn argument(&mut self) -> Option<f64> {
        if self.text.get(self.at) == Some(&'(') {
            self.atom()
        } else {
            self.signed()
        }
    }

    fn atom(&mut self) -> Option<f64> {
        const FUNCTIONS: [(&str, Function); 11] = [
            ("sqrt", f64::sqrt),
            ("√", f64::sqrt),
            ("asin", |x| x.asin().to_degrees()),
            ("acos", |x| x.acos().to_degrees()),
            ("atan", |x| x.atan().to_degrees()),
            ("sin", |x| round(x.to_radians().sin())),
            ("cos", |x| round(x.to_radians().cos())),
            ("tan", |x| {
                let below = round(x.to_radians().cos());
                if below == 0. {
                    f64::NAN
                } else {
                    round(x.to_radians().tan())
                }
            }),
            ("abs", f64::abs),
            ("log", f64::log10),
            ("ln", f64::ln),
        ];
        for (name, function) in FUNCTIONS {
            if self.eat(name) {
                return Some(function(self.argument()?));
            }
        }
        if self.eat("pi") || self.eat("π") {
            return Some(std::f64::consts::PI);
        }
        if self.eat("(") {
            let value = self.sum()?;
            return self.eat(")").then_some(value);
        }
        for (prefix, base) in [("0x", 16), ("0b", 2)] {
            if self.eat(prefix) {
                let digits = self.take(|c| c.is_digit(base));
                return i64::from_str_radix(&digits, base).ok().map(|v| v as f64);
            }
        }
        self.take(|c| c.is_ascii_digit() || c == '.').parse().ok()
    }

    fn take(&mut self, wanted: impl Fn(char) -> bool) -> String {
        let found: String = self.text[self.at..]
            .iter()
            .take_while(|c| wanted(**c))
            .collect();
        self.at += found.chars().count();
        found
    }
}

/// Whole multiples of 180 degrees come out as exactly zero.
fn round(value: f64) -> f64 {
    (value * 1e14).round() / 1e14
}

/// `digits` significant digits, so 0.1 + 0.2 reads as 0.3.
fn show(value: f64, digits: usize) -> String {
    let short: f64 = format!("{value:.*e}", digits - 1).parse().unwrap_or(value);
    if short != 0. && !(1e-9..1e15).contains(&short.abs()) {
        let text = format!("{short:e}");
        match text.split_once('e') {
            Some((number, power)) => format!("{number} × 10^{power}"),
            None => text,
        }
    } else {
        // Adding zero turns -0 into 0.
        format!("{}", short + 0.)
    }
}

/// Units of one kind: the names people type, the size in the first unit, and
/// how the answer names it.
type Kind = &'static [(&'static [&'static str], f64, &'static str)];

const KINDS: [Kind; 9] = [
    &[
        (&["m", "meter", "meters", "metre", "metres"], 1., "m"),
        (&["mm", "millimeter", "millimeters"], 0.001, "mm"),
        (&["cm", "centimeter", "centimeters"], 0.01, "cm"),
        (&["km", "kilometer", "kilometers"], 1000., "km"),
        (&["in", "inch", "inches", "\""], 0.0254, "in"),
        (&["ft", "foot", "feet"], 0.3048, "ft"),
        (&["yd", "yard", "yards"], 0.9144, "yd"),
        (&["mi", "mile", "miles"], 1609.344, "miles"),
    ],
    &[
        (&["kg", "kilo", "kilos", "kilogram", "kilograms"], 1., "kg"),
        (&["g", "gram", "grams"], 0.001, "g"),
        (&["t", "ton", "tons", "tonne", "tonnes"], 1000., "t"),
        (&["oz", "ounce", "ounces"], 0.028_349_523_125, "oz"),
        (&["lb", "lbs", "pound", "pounds"], 0.453_592_37, "lb"),
    ],
    &[
        (&["b", "byte", "bytes"], 1., "bytes"),
        (&["bit", "bits"], 0.125, "bits"),
        (&["kb"], 1e3, "kB"),
        (&["mb"], 1e6, "MB"),
        (&["gb"], 1e9, "GB"),
        (&["tb"], 1e12, "TB"),
        (&["kib"], 1024., "KiB"),
        (&["mib"], 1_048_576., "MiB"),
        (&["gib"], 1_073_741_824., "GiB"),
        (&["tib"], 1_099_511_627_776., "TiB"),
    ],
    &[
        (&["m/s", "mps"], 1., "m/s"),
        (&["km/h", "kmh", "kph"], 1. / 3.6, "km/h"),
        (&["mph"], 0.447_04, "mph"),
        (&["knot", "knots", "kn"], 1852. / 3600., "knots"),
    ],
    &[
        (&["m2", "m²", "sqm"], 1., "m²"),
        (&["cm2", "cm²"], 1e-4, "cm²"),
        (&["km2", "km²"], 1e6, "km²"),
        (&["ha", "hectare", "hectares"], 1e4, "ha"),
        (&["ft2", "ft²", "sqft"], 0.092_903_04, "ft²"),
        (&["acre", "acres"], 4_046.856_422_4, "acres"),
    ],
    &[
        (&["l", "liter", "liters", "litre", "litres"], 1., "l"),
        (&["ml"], 0.001, "ml"),
        (&["cl"], 0.01, "cl"),
        (&["dl"], 0.1, "dl"),
        (&["gal", "gallon", "gallons"], 3.785_411_784, "US gallons"),
        (&["pint", "pints"], 0.473_176_473, "US pints"),
        (&["cup", "cups"], 0.236_588_236_5, "US cups"),
        (&["tbsp"], 0.014_786_764_781_25, "US tbsp"),
        (&["tsp"], 0.004_928_921_593_75, "US tsp"),
    ],
    &[
        (&["s", "sec", "second", "seconds"], 1., "seconds"),
        (&["min", "minute", "minutes"], 60., "minutes"),
        (&["h", "hour", "hours"], 3600., "hours"),
        (&["day", "days"], 86_400., "days"),
        (&["week", "weeks"], 604_800., "weeks"),
    ],
    &[
        (&["bar"], 1., "bar"),
        (&["psi"], 0.068_947_572_931_683_6, "psi"),
        (&["kpa"], 0.01, "kPa"),
        (&["hpa", "mbar"], 0.001, "hPa"),
    ],
    &[
        (&["kj"], 1., "kJ"),
        (&["kcal"], 4.184, "kcal"),
        (&["kwh"], 3600., "kWh"),
    ],
];

/// `10 km in miles`, `5'` style shortcuts left out on purpose.
fn convert(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    // In `10 cm in in`, the last word is the unit.
    let middle = (1..words.len().checked_sub(1)?)
        .rev()
        .find(|index| ["in", "to", "as", "="].contains(&words[*index]))?;
    let (left, target) = (words[..middle].join(" "), words[middle + 1..].join(" "));
    if let Some(answer) = temperature(&left, &target) {
        return Some(answer);
    }
    KINDS.iter().find_map(|kind| {
        let (_, size, name) = kind
            .iter()
            .find(|(names, ..)| names.contains(&target.as_str()))?;
        // The longest name that fits: `5 km` ends with `m` too.
        let (amount, from) = kind
            .iter()
            .flat_map(|(names, size, _)| names.iter().map(move |name| (*name, *size)))
            .filter_map(|(name, size)| Some((left.strip_suffix(name)?, size)))
            .min_by_key(|(amount, _)| amount.len())?;
        let value = evaluate(amount)? * from / size;
        Some(format!("{} {name}", show(value, 7)))
    })
}

fn temperature(left: &str, target: &str) -> Option<String> {
    let unit = |name: &str| match name.trim_start_matches(['°', ' ']) {
        "c" | "celsius" => Some('C'),
        "f" | "fahrenheit" => Some('F'),
        "k" | "kelvin" => Some('K'),
        _ => None,
    };
    let to = unit(target)?;
    let split = left.rfind(|c: char| c.is_ascii_digit() || c == ')')? + 1;
    let (amount, from) = (evaluate(&left[..split])?, unit(&left[split..])?);
    let celsius = match from {
        'F' => (amount - 32.) / 1.8,
        'K' => amount - 273.15,
        _ => amount,
    };
    if celsius < -273.15 {
        return None;
    }
    Some(match to {
        'F' => format!("{} °F", show(celsius * 1.8 + 32., 7)),
        'K' => format!("{} K", show(celsius + 273.15, 7)),
        _ => format!("{} °C", show(celsius, 7)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(text: &str, expected: &str) {
        assert_eq!(answer(text).as_deref(), Some(expected), "{text}");
    }

    #[test]
    fn sums_follow_the_usual_order() {
        is("2+2*2", "6");
        is("(2+2)*2 =", "8");
        is("-3^2", "-9");
        is("2^3^2", "512");
        is("7/2", "3.5");
        is("10 mod 3", "1");
        is("0.1+0.2", "0.3");
        is("5!", "120");
        is("√16 + sqrt(9)", "7");
        is("sin(30)^2", "0.25");
        is("cos 90", "0");
        is("0xff + 1", "256");
        is("2 × 3 ÷ 4", "1.5");
        is("2*π", "6.28318530717959");
        is("100-50-25", "25");
        is("0.5+1", "1.5");
        is("9^20", "1.21576654590569 × 10^19");
    }

    #[test]
    fn percent_works_as_on_a_calculator() {
        is("15 % of 80", "12");
        is("15% of 80", "12");
        is("80 + 15%", "92");
        is("80 - 15 %", "68");
        is("200 * 10%", "20");
    }

    #[test]
    fn numbers_are_read_only_when_their_meaning_is_clear() {
        is("1,5 * 2", "3");
        is("0,125 * 2", "0.25");
        is("1,234,567 + 1", "1234568");
        is("1,234.5 * 2", "2469");
        assert_eq!(answer("1,234 * 2"), None);
        assert_eq!(answer("1,23,4 + 1"), None);
    }

    #[test]
    fn units_are_converted() {
        is("10 km in miles", "6.213712 miles");
        is("5 in to cm", "12.7 cm");
        is("10 cm in in", "3.937008 in");
        is("5km to m", "5000 m");
        is("2 * 3 ft in m", "1.8288 m");
        is("100 km/h in mph", "62.13712 mph");
        is("1 GiB in MB", "1073.742 MB");
        is("20 c in f", "68 °F");
        is("-40 °F to celsius", "-40 °C");
        is("0 k in c", "-273.15 °C");
        is("90 min in hours", "1.5 hours");
        assert_eq!(answer("5 km in kg"), None);
        assert_eq!(answer("-300 c in f"), None);
    }

    #[test]
    fn ordinary_searches_have_no_answer() {
        for text in [
            "",
            "firefox",
            "2024",
            "-5",
            "3.14",
            "7zip",
            "photo-2024",
            "report 2 final",
            "e",
            "log",
            "1 password",
            "c++",
            "how to",
            "3 in",
            "in 5",
            "sin",
            "5 +",
            "(2",
            "2)",
            "1/0",
            "171!",
            "0x",
            "tan 90",
            "2024-12-24",
            "24/12/2024",
            "070-123 45 67",
            "+46 70-1234567",
            "ln(-1)",
            "2024-12-24-notes",
            "802.11",
            "%",
            "...",
            "1..2+1",
        ] {
            assert_eq!(answer(text), None, "{text}");
        }
    }

    #[test]
    fn strange_input_ends_quickly() {
        assert_eq!(answer(&"(".repeat(150)), None);
        assert_eq!(answer(&format!("{}1", "-(".repeat(90))), None);
        assert_eq!(answer(&"9^".repeat(150)), None);
        assert_eq!(answer("9^9^9^9"), None);
        assert_eq!(answer("1 é in ü"), None);
        assert_eq!(answer("°1 in °c"), None);
    }
}
