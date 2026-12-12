//! callExtension argument values as Arma passes them: strings quoted (with "" escapes),
//! numbers and booleans as text.

#[must_use]
pub fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1].replace("\"\"", "\"")
    } else {
        s.to_string()
    }
}

pub struct Args(pub Vec<String>);

impl Args {
    pub fn str(&self, i: usize) -> Result<String, String> {
        self.0.get(i).map(|s| unquote(s)).ok_or_else(|| format!("missing argument {i}"))
    }
    pub fn f32(&self, i: usize) -> Result<f32, String> {
        let s = self.str(i)?;
        s.trim().parse().map_err(|_| format!("argument {i} is not a number: {s}"))
    }
    pub fn bool(&self, i: usize) -> Result<bool, String> {
        let s = self.str(i)?;
        match s.trim() {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err(format!("argument {i} is not a boolean: {s}")),
        }
    }
}
