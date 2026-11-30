//! Observable expressions: arithmetic over model ids, the whitelist of the Python `ast` checker
//! (numbers, `+ - * / **`, unary +/-, `[S1]`, and `exp log ln log10 sqrt abs sin cos tanh min max pow`).

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    Var(usize),
    Neg(Box<Expr>),
    Bin(u8, Box<Expr>, Box<Expr>),
    Call(&'static str, Vec<Expr>),
}

const FUNCS: [(&str, usize); 12] = [("exp", 1), ("log", 1), ("ln", 1), ("log10", 1), ("sqrt", 1), ("abs", 1),
    ("sin", 1), ("cos", 1), ("tanh", 1), ("min", 2), ("max", 2), ("pow", 2)];

#[derive(Debug, Clone, PartialEq)]
enum Tok { Num(f64), Name(String), Str, Op(&'static str) }

/// Python's repr of a str: single quotes unless the text has one and no double quote.
pub fn py_repr(s: &str) -> String {
    if s.contains('\'') && !s.contains('"') { format!("\"{s}\"") } else { format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")) }
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() { i += 1; continue; }
        if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == '_') { i += 1; }
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                let mut j = i + 1;
                if j < c.len() && (c[j] == '+' || c[j] == '-') { j += 1; }
                if j < c.len() && c[j].is_ascii_digit() {
                    i = j;
                    while i < c.len() && c[i].is_ascii_digit() { i += 1; }
                }
            }
            let t: String = c[st..i].iter().filter(|&&x| x != '_').collect();
            if i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { return Err("invalid syntax".into()); }
            out.push(Tok::Num(t.parse().map_err(|_| "invalid syntax".to_string())?));
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1; }
            if i < c.len() && (c[i] == '\'' || c[i] == '"') { return Err("invalid syntax".into()); } // b'..', f'..' prefixes
            out.push(Tok::Name(c[st..i].iter().collect()));
        } else if ch == '\'' || ch == '"' {
            i += 1;
            while i < c.len() && c[i] != ch { if c[i] == '\\' { i += 1; } i += 1; }
            if i >= c.len() { return Err("unterminated string literal".into()); }
            i += 1;
            out.push(Tok::Str);
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            let op = ["**", "//", "==", "!=", "<=", ">=", "<<", ">>"].into_iter().find(|o| *o == two)
                .or_else(|| ["+", "-", "*", "/", "(", ")", "[", "]", ",", "%", "<", ">", "&", "|", "^", "~", ".", "@", "="]
                    .into_iter().find(|o| o.starts_with(ch)))
                .ok_or_else(|| "invalid syntax".to_string())?;
            i += op.len();
            out.push(Tok::Op(op));
        }
    }
    Ok(out)
}

struct P<'a> { t: Vec<Tok>, i: usize, names: &'a mut Vec<String> }

impl P<'_> {
    fn peek(&self) -> Option<&Tok> { self.t.get(self.i) }
    fn op(&self, o: &str) -> bool { matches!(self.peek(), Some(Tok::Op(x)) if *x == o) }
    fn var(&mut self, n: String) -> Expr {
        let k = self.names.iter().position(|x| *x == n).unwrap_or_else(|| { self.names.push(n); self.names.len() - 1 });
        Expr::Var(k)
    }
    fn sum(&mut self) -> Result<Expr, String> {
        let mut a = self.term()?;
        while self.op("+") || self.op("-") {
            let o = if self.op("+") { b'+' } else { b'-' };
            self.i += 1;
            a = Expr::Bin(o, Box::new(a), Box::new(self.term()?));
        }
        if self.op("<") || self.op(">") || self.op("==") || self.op("!=") || self.op("<=") || self.op(">=") { return Err("unsupported syntax Compare".into()); }
        if self.op("%") || self.op("//") || self.op("@") || self.op("&") || self.op("|") || self.op("^") || self.op("<<") || self.op(">>") { return Err("unsupported syntax BinOp".into()); }
        Ok(a)
    }
    fn term(&mut self) -> Result<Expr, String> {
        let mut a = self.factor()?;
        while self.op("*") || self.op("/") {
            let o = if self.op("*") { b'*' } else { b'/' };
            self.i += 1;
            a = Expr::Bin(o, Box::new(a), Box::new(self.factor()?));
        }
        if self.op("%") || self.op("//") || self.op("@") { return Err("unsupported syntax BinOp".into()); }
        Ok(a)
    }
    fn factor(&mut self) -> Result<Expr, String> {
        if self.op("-") { self.i += 1; return Ok(Expr::Neg(Box::new(self.factor()?))); }
        if self.op("+") { self.i += 1; return self.factor(); }
        if self.op("~") { return Err("unsupported syntax UnaryOp".into()); }
        let a = self.atom()?;
        if self.op("**") { self.i += 1; return Ok(Expr::Bin(b'^', Box::new(a), Box::new(self.factor()?))); }
        Ok(a)
    }
    fn atom(&mut self) -> Result<Expr, String> {
        let t = self.peek().cloned().ok_or("invalid syntax")?;
        self.i += 1;
        let e = match t {
            Tok::Num(v) => Expr::Num(v),
            Tok::Str => return Err("unsupported syntax Constant".into()),
            Tok::Name(n) if ["True", "False", "None"].contains(&n.as_str()) => return Err("unsupported syntax Constant".into()),
            Tok::Name(n) => {
                let f = FUNCS.iter().find(|(f, _)| *f == n);
                if self.op("(") {
                    let Some(&(f, arity)) = f else { return Err("unsupported syntax Call".into()) };
                    self.i += 1;
                    let mut args = vec![];
                    while !self.op(")") {
                        args.push(self.sum()?);
                        if self.op(",") { self.i += 1; } else if !self.op(")") { return Err("invalid syntax".into()); }
                    }
                    self.i += 1;
                    if args.len() != arity { return Err(format!("{f} takes {arity} argument(s), got {}", args.len())); }
                    Expr::Call(f, args)
                } else if f.is_some() {
                    return Err(format!("function name {} used as a value", py_repr(&n)));
                } else {
                    self.var(n)
                }
            }
            Tok::Op("(") => {
                let e = self.sum()?;
                if self.op(",") { return Err("unsupported syntax Tuple".into()); }
                if !self.op(")") { return Err("invalid syntax".into()); }
                self.i += 1;
                e
            }
            Tok::Op("[") => match (self.t.get(self.i).cloned(), self.t.get(self.i + 1)) {
                (Some(Tok::Name(n)), Some(Tok::Op("]"))) if !FUNCS.iter().any(|(f, _)| *f == n) => { self.i += 2; self.var(n) }
                _ => return Err("unsupported syntax List".into()),
            },
            _ => return Err("invalid syntax".into()),
        };
        if self.op("(") { return Err("unsupported syntax Call".into()); }
        if self.op("[") { return Err("unsupported syntax Subscript".into()); }
        if self.op(".") { return Err("unsupported syntax Attribute".into()); }
        Ok(e)
    }
}

/// Parse; returns the tree and the model ids it reads (Var(i) = names[i]).
pub fn parse(src: &str) -> Result<(Expr, Vec<String>), String> {
    let mut names = vec![];
    let src = src.trim();
    let mut p = P { t: lex(src)?, i: 0, names: &mut names };
    let e = p.sum().map_err(|m| if m.starts_with("unsupported") { format!("{m} in {}", py_repr(src)) } else { m })?;
    if p.i != p.t.len() { return Err("invalid syntax".into()); }
    Ok((e, names))
}

pub fn eval(e: &Expr, env: &[f64]) -> f64 {
    match e {
        Expr::Num(v) => *v,
        Expr::Var(i) => env[*i],
        Expr::Neg(a) => -eval(a, env),
        Expr::Bin(o, a, b) => {
            let (a, b) = (eval(a, env), eval(b, env));
            match o { b'+' => a + b, b'-' => a - b, b'*' => a * b, b'/' => a / b, _ => a.powf(b) }
        }
        Expr::Call(f, a) => {
            let x = eval(&a[0], env);
            let y = || eval(&a[1], env);
            match *f {
                "exp" => x.exp(), "log" | "ln" => x.ln(), "log10" => x.log10(), "sqrt" => x.sqrt(), "abs" => x.abs(),
                "sin" => x.sin(), "cos" => x.cos(), "tanh" => x.tanh(),
                // numpy minimum/maximum propagate NaN
                "min" => { let y = y(); if x.is_nan() || y.is_nan() { f64::NAN } else { x.min(y) } }
                "max" => { let y = y(); if x.is_nan() || y.is_nan() { f64::NAN } else { x.max(y) } }
                _ => x.powf(y()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grammar() {
        let (e, n) = parse("-2**2 + [S1]*log(S2) / pow(2, 3) + 2**-1").unwrap();
        assert_eq!(n, ["S1", "S2"]);
        assert!((eval(&e, &[3.0, std::f64::consts::E]) - (-4.0 + 3.0 / 8.0 + 0.5)).abs() < 1e-12);
        assert_eq!(parse("2**3**2").map(|(e, _)| eval(&e, &[])).unwrap(), 512.0);
        assert_eq!(parse("__import__('os')").unwrap_err(), "unsupported syntax Call in \"__import__('os')\"");
        for bad in ["S1 == 2", "S1 % 2", "exp", "a.b", "(a, b)", "[1]", "x[0]", "S1 +", "'a'"] { assert!(parse(bad).is_err(), "{bad}"); }
    }
}
