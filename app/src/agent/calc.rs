//! `calculate`'s expressions: numbers and names with + - * /, parentheses
//! and a leading sign; each name's value comes from the caller.

/// What a malformed expression tells the model.
const FORM: &str = "Write it with numbers, transactions' handles, + - * / and parentheses.";

/// Parentheses and signs nested at most this deep, so a model's expression
/// can't run the parser out of stack.
const DEPTH: usize = 64;

// ----------------------------------------------------------------------------
/// The value of `expr`, each name looked up by `value`; else what is wrong,
/// in words for the model.
pub fn evaluate(
    expr: &str,
    value: &mut dyn FnMut(&str) -> Result<f64, String>,
) -> Result<f64, String> {
    let mut parser = Parser {
        tokens: tokens(expr)?,
        at: 0,
        depth: 0,
        value,
    };
    let result = parser.sum()?;
    if parser.at < parser.tokens.len() {
        return Err(FORM.to_string());
    }
    Ok(result)
}

// ----------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Op(char),
}

// ----------------------------------------------------------------------------
fn tokens(expr: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut chars = expr.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c.is_ascii_digit() || c == '.' {
            let mut number = String::new();
            while let Some(&d) = chars.peek().filter(|d| d.is_ascii_digit() || **d == '.') {
                number.push(d);
                chars.next();
            }
            out.push(Token::Number(number.parse().map_err(|_| FORM.to_string())?));
        } else if c.is_ascii_alphabetic() {
            let mut name = String::new();
            while let Some(&d) = chars.peek().filter(|d| d.is_ascii_alphanumeric()) {
                name.push(d);
                chars.next();
            }
            out.push(Token::Name(name));
        } else if "+-*/()".contains(c) {
            out.push(Token::Op(c));
            chars.next();
        } else {
            return Err(FORM.to_string());
        }
    }
    Ok(out)
}

// ----------------------------------------------------------------------------
struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    value: &'a mut dyn FnMut(&str) -> Result<f64, String>,
}

impl Parser<'_> {
    // ------------------------------------------------------------------------
    fn op(&self, ops: &str) -> Option<char> {
        match self.tokens.get(self.at) {
            Some(Token::Op(c)) if ops.contains(*c) => Some(*c),
            _ => None,
        }
    }

    // ------------------------------------------------------------------------
    fn sum(&mut self) -> Result<f64, String> {
        let mut sum = self.product()?;
        while let Some(op) = self.op("+-") {
            self.at += 1;
            let next = self.product()?;
            sum = if op == '+' { sum + next } else { sum - next };
        }
        Ok(sum)
    }

    // ------------------------------------------------------------------------
    fn product(&mut self) -> Result<f64, String> {
        let mut product = self.factor()?;
        while let Some(op) = self.op("*/") {
            self.at += 1;
            let next = self.factor()?;
            if op == '/' && next == 0.0 {
                return Err("Division by zero.".to_string());
            }
            product = if op == '*' {
                product * next
            } else {
                product / next
            };
        }
        Ok(product)
    }

    // ------------------------------------------------------------------------
    fn factor(&mut self) -> Result<f64, String> {
        self.depth += 1;
        if self.depth > DEPTH {
            return Err("Nested too deep: write it flatter.".to_string());
        }
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        let value = match token {
            Some(Token::Op('-')) => self.factor().map(|v| -v),
            Some(Token::Op('+')) => self.factor(),
            Some(Token::Op('(')) => {
                let inner = self.sum()?;
                if self.op(")").is_none() {
                    return Err(FORM.to_string());
                }
                self.at += 1;
                Ok(inner)
            }
            Some(Token::Number(n)) => Ok(n),
            Some(Token::Name(name)) => (self.value)(&name),
            _ => Err(FORM.to_string()),
        };
        self.depth -= 1;
        value
    }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    /// The value of `expr` in hundredths.
    fn run(expr: &str) -> Result<i64, String> {
        let value = evaluate(expr, &mut |name| match name {
            "e1" => Ok(-1150.0),
            "e2" => Ok(-4.9),
            "e3" => Ok(775.0),
            _ => Err(format!("{name} is no transaction.")),
        });
        value.map(|v| (v * 100.0).round() as i64)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn numbers_and_names_follow_the_usual_order() {
        assert_eq!(run("e1 + e2"), Ok(-115490));
        assert_eq!(run("2 + 3 * 4"), Ok(1400));
        assert_eq!(run("(2 + 3) * 4"), Ok(2000));
        assert_eq!(run("(e1 + e3) / 2"), Ok(-18750));
        assert_eq!(run("e3 - e1"), Ok(192500));
        assert_eq!(run("-e1 - -e2"), Ok(114510));
        assert_eq!(run("10 / 4 / 5"), Ok(50));
        assert_eq!(run("0.5*4"), Ok(200));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_is_wrong_is_said_in_words() {
        assert_eq!(run("e9 + 1"), Err("e9 is no transaction.".to_string()));
        assert_eq!(run("e1 / (e3 - 775)"), Err("Division by zero.".to_string()));
        for wrong in [
            "", "e1 +", "(e1 + e3", "e1 e3", "1.2.3", "e1 % 2", "e1 + e3)",
        ] {
            assert_eq!(run(wrong), Err(FORM.to_string()), "{wrong}");
        }
        let deep = format!("{}1{}", "(".repeat(100), ")".repeat(100));
        assert!(run(&deep).unwrap_err().starts_with("Nested too deep"));
    }
}
