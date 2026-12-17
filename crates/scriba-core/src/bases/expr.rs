//! Parser das expressões de filtro de uma base (as folhas de [`super::Filter`]).
//!
//! Só o subconjunto documentado é aceito; o resto vira [`ExprError::Unsupported`]
//! para a interface mostrar erro em vez de ignorar o filtro.

use super::model::PropertyRef;

/// Os campos `file.` que o Scriba sabe ler (o resto é erro, nunca célula vazia).
pub(super) const FILE_FIELDS: &[&str] = &[
    "name", "path", "folder", "ext", "size", "mtime", "ctime", "tags",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
    Prop(PropertyRef),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Cmp(Box<Expr>, CmpOp, Box<Expr>),
    /// `file.inFolder("pasta")`.
    InFolder(String),
    /// `file.hasTag("a", "b")`: verdadeiro se tiver qualquer uma.
    HasTag(Vec<String>),
    /// `x.contains(v)`.
    Contains(Box<Expr>, Box<Expr>),
    /// `x.isEmpty()`.
    IsEmpty(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprError {
    /// Sintaxe válida do Obsidian que ainda não é interpretada, com o trecho.
    Unsupported(String),
    /// Texto malformado.
    Syntax(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Str(String),
    Num(f64),
    Ident(String),
    Cmp(CmpOp),
    /// `+ - * / %`.
    Arith(char),
    Bang,
    And,
    Or,
    LParen,
    RParen,
    Comma,
    Dot,
    LBracket,
    RBracket,
}

fn syntax<T>(msg: impl Into<String>) -> Result<T, ExprError> {
    Err(ExprError::Syntax(msg.into()))
}

fn tokenize(text: &str) -> Result<Vec<Tok>, ExprError> {
    let chars: Vec<char> = text.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1).copied();
        let two = |a: char, b: char| c == a && next == Some(b);
        let (tok, len) = match c {
            c if c.is_whitespace() => {
                i += 1;
                continue;
            }
            '"' | '\'' => {
                let (s, len) = string_lit(chars.get(i..).unwrap_or_default())?;
                (Tok::Str(s), len)
            }
            c if c.is_ascii_digit() => number_lit(chars.get(i..).unwrap_or_default())?,
            c if c.is_alphabetic() || c == '_' => {
                let word: String = chars
                    .get(i..)
                    .unwrap_or_default()
                    .iter()
                    .take_while(|c| c.is_alphanumeric() || **c == '_')
                    .collect();
                let len = word.chars().count();
                (Tok::Ident(word), len)
            }
            _ if two('=', '=') => (Tok::Cmp(CmpOp::Eq), 2),
            _ if two('!', '=') => (Tok::Cmp(CmpOp::Ne), 2),
            _ if two('>', '=') => (Tok::Cmp(CmpOp::Ge), 2),
            _ if two('<', '=') => (Tok::Cmp(CmpOp::Le), 2),
            _ if two('&', '&') => (Tok::And, 2),
            _ if two('|', '|') => (Tok::Or, 2),
            '>' => (Tok::Cmp(CmpOp::Gt), 1),
            '<' => (Tok::Cmp(CmpOp::Lt), 1),
            '!' => (Tok::Bang, 1),
            '(' => (Tok::LParen, 1),
            ')' => (Tok::RParen, 1),
            ',' => (Tok::Comma, 1),
            '.' => (Tok::Dot, 1),
            '[' => (Tok::LBracket, 1),
            ']' => (Tok::RBracket, 1),
            '+' | '-' | '*' | '/' | '%' => (Tok::Arith(c), 1),
            other => return syntax(format!("caractere inesperado `{other}`")),
        };
        toks.push(tok);
        i += len;
    }
    Ok(toks)
}

/// Lê um texto entre aspas no começo de `chars`; devolve o valor e o tamanho consumido.
fn string_lit(chars: &[char]) -> Result<(String, usize), ExprError> {
    let Some(&quote) = chars.first() else {
        return syntax("texto vazio");
    };
    let mut out = String::new();
    let mut i = 1;
    while let Some(&c) = chars.get(i) {
        i += 1;
        match c {
            c if c == quote => return Ok((out, i)),
            '\\' => match chars.get(i) {
                Some('n') => {
                    out.push('\n');
                    i += 1;
                }
                Some(&e) => {
                    out.push(e);
                    i += 1;
                }
                None => break,
            },
            c => out.push(c),
        }
    }
    syntax("texto sem fechar aspas")
}

fn number_lit(chars: &[char]) -> Result<(Tok, usize), ExprError> {
    let mut len = chars.iter().take_while(|c| c.is_ascii_digit()).count();
    let has_fraction =
        chars.get(len) == Some(&'.') && chars.get(len + 1).is_some_and(char::is_ascii_digit);
    if has_fraction {
        len += 1 + chars
            .get(len + 1..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
    }
    let text: String = chars.iter().take(len).collect();
    match text.parse() {
        Ok(n) => Ok((Tok::Num(n), len)),
        Err(_) => syntax(format!("número inválido `{text}`")),
    }
}

/// Lê a expressão de uma folha de filtro.
pub fn parse_expr(text: &str) -> Result<Expr, ExprError> {
    let mut parser = Parser {
        toks: tokenize(text)?,
        pos: 0,
    };
    let expr = parser.or()?;
    match parser.peek() {
        None => Ok(expr),
        Some(tok) => Err(unexpected(tok)),
    }
}

fn unexpected(tok: &Tok) -> ExprError {
    match tok {
        Tok::Arith(c) => ExprError::Unsupported(c.to_string()),
        Tok::LBracket => ExprError::Unsupported("[".into()),
        Tok::RBracket => ExprError::Syntax("`]` sem `[`".into()),
        other => ExprError::Syntax(format!("trecho inesperado {other:?}")),
    }
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&Tok> {
        self.toks.get(self.pos + offset)
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        let found = self.peek() == Some(tok);
        if found {
            self.pos += 1;
        }
        found
    }

    fn expect(&mut self, tok: &Tok) -> Result<(), ExprError> {
        if self.eat(tok) {
            return Ok(());
        }
        match self.peek() {
            Some(other) => Err(unexpected(other)),
            None => syntax("end of expression"),
        }
    }

    fn or(&mut self) -> Result<Expr, ExprError> {
        let mut left = self.and()?;
        while self.eat(&Tok::Or) {
            left = Expr::Or(Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, ExprError> {
        let mut left = self.comparison()?;
        while self.eat(&Tok::And) {
            left = Expr::And(Box::new(left), Box::new(self.comparison()?));
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr, ExprError> {
        let left = self.unary()?;
        let Some(&Tok::Cmp(op)) = self.peek() else {
            return Ok(left);
        };
        self.pos += 1;
        Ok(Expr::Cmp(Box::new(left), op, Box::new(self.unary()?)))
    }

    fn unary(&mut self) -> Result<Expr, ExprError> {
        if self.eat(&Tok::Bang) {
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        let atom = self.atom()?;
        self.methods(atom)
    }

    fn atom(&mut self) -> Result<Expr, ExprError> {
        let Some(tok) = self.peek().cloned() else {
            return syntax("expressão incompleta");
        };
        self.pos += 1;
        match tok {
            Tok::Str(s) => Ok(Expr::Str(s)),
            Tok::Num(n) => Ok(Expr::Num(n)),
            Tok::Arith('-') => match self.peek().cloned() {
                Some(Tok::Num(n)) => {
                    self.pos += 1;
                    Ok(Expr::Num(-n))
                }
                _ => Err(ExprError::Unsupported("-".into())),
            },
            Tok::LParen => {
                let inner = self.or()?;
                self.expect(&Tok::RParen)?;
                Ok(inner)
            }
            Tok::Ident(name) => self.ident(name),
            other => Err(unexpected(&other)),
        }
    }

    fn ident(&mut self, name: String) -> Result<Expr, ExprError> {
        match name.as_str() {
            "true" => return Ok(Expr::Bool(true)),
            "false" => return Ok(Expr::Bool(false)),
            "null" => return Ok(Expr::Null),
            _ => {}
        }
        if self.peek() == Some(&Tok::LParen) {
            return Err(ExprError::Unsupported(format!("{name}(")));
        }
        match name.as_str() {
            "note" => self.note_ref(),
            "file" => self.file_ref(),
            "this" | "formula" => Err(ExprError::Unsupported(name)),
            _ => Ok(Expr::Prop(PropertyRef::Note(name))),
        }
    }

    /// `note.nome` ou `note["nome com espaços"]`.
    fn note_ref(&mut self) -> Result<Expr, ExprError> {
        if self.eat(&Tok::LBracket) {
            let Some(Tok::Str(name)) = self.peek().cloned() else {
                return Err(ExprError::Unsupported("note[".into()));
            };
            self.pos += 1;
            self.expect(&Tok::RBracket)?;
            return Ok(Expr::Prop(PropertyRef::Note(name)));
        }
        let name = self.field("note")?;
        Ok(Expr::Prop(PropertyRef::Note(name)))
    }

    /// `file.campo` ou uma função `file.f(...)`.
    fn file_ref(&mut self) -> Result<Expr, ExprError> {
        if self.peek() == Some(&Tok::Dot)
            && self.peek_at(2) == Some(&Tok::LParen)
            && let Some(Tok::Ident(func)) = self.peek_at(1).cloned()
        {
            self.pos += 2;
            return self.file_function(&func);
        }
        let name = self.field("file")?;
        if !FILE_FIELDS.contains(&name.as_str()) {
            return Err(ExprError::Unsupported(format!("file.{name}")));
        }
        Ok(Expr::Prop(PropertyRef::File(name)))
    }

    /// O `.campo` depois de `note` ou `file`.
    fn field(&mut self, base: &str) -> Result<String, ExprError> {
        match (self.peek(), self.peek_at(1)) {
            (Some(Tok::Dot), Some(Tok::Ident(name))) => {
                let name = name.clone();
                self.pos += 2;
                Ok(name)
            }
            _ => Err(ExprError::Unsupported(base.to_string())),
        }
    }

    fn file_function(&mut self, func: &str) -> Result<Expr, ExprError> {
        let args = self.args()?;
        let texts: Option<Vec<String>> = args
            .into_iter()
            .map(|a| if let Expr::Str(s) = a { Some(s) } else { None })
            .collect();
        match (func, texts.as_deref()) {
            ("inFolder", Some([folder])) => Ok(Expr::InFolder(folder.clone())),
            ("hasTag", Some(t)) if !t.is_empty() => Ok(Expr::HasTag(t.to_vec())),
            ("inFolder" | "hasTag", _) => syntax(format!("argumentos inválidos em file.{func}")),
            _ => Err(ExprError::Unsupported(format!("file.{func}("))),
        }
    }

    /// Argumentos entre parênteses, já com o `(` na frente.
    fn args(&mut self) -> Result<Vec<Expr>, ExprError> {
        self.expect(&Tok::LParen)?;
        let mut args = Vec::new();
        if self.eat(&Tok::RParen) {
            return Ok(args);
        }
        loop {
            args.push(self.or()?);
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        Ok(args)
    }

    /// Métodos encadeados `.contains(v)` e `.isEmpty()`.
    fn methods(&mut self, mut recv: Expr) -> Result<Expr, ExprError> {
        while self.eat(&Tok::Dot) {
            let Some(Tok::Ident(name)) = self.peek().cloned() else {
                return syntax("esperava o nome de um método");
            };
            self.pos += 1;
            if self.peek() != Some(&Tok::LParen) {
                return Err(ExprError::Unsupported(format!(".{name}")));
            }
            let mut args = self.args()?.into_iter();
            recv = match (name.as_str(), args.next(), args.next()) {
                ("contains", Some(arg), None) => Expr::Contains(Box::new(recv), Box::new(arg)),
                ("isEmpty", None, None) => Expr::IsEmpty(Box::new(recv)),
                _ => return Err(ExprError::Unsupported(format!(".{name}("))),
            };
        }
        Ok(recv)
    }
}
