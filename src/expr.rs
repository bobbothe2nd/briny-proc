use alloc::{string::ToString, boxed::Box};
use proc_macro::{Delimiter, Spacing, Span, TokenStream, TokenTree};

use crate::{
    error,
    tok::{is_ident, is_punct},
};

#[derive(Clone, Copy, Debug)]
enum ExprErrorKind {
    ExpectedExpression,
    UnclosedGenerics,
    ExpectedOperand,
    UnclosedClosureParameters,
}

/// Extracts an entire expression from a token stream
pub fn extract_expr<I>(iter: &mut I) -> Result<TokenStream, TokenStream>
where
    I: Iterator<Item = TokenTree> + Clone,
{
    let tokens: Box<[TokenTree]> = iter.clone().collect();

    if tokens.is_empty() {
        return Err(
            ExprError::new(Span::call_site(), ExprErrorKind::ExpectedExpression)
                .into_compile_error(),
        );
    }

    let mut scanner = ExprScanner::new(&tokens);
    let eaten = scanner.scan()?;

    if eaten == 0 {
        return Err(
            ExprError::new(tokens[0].span(), ExprErrorKind::ExpectedExpression)
                .into_compile_error(),
        );
    }

    let mut result = TokenStream::new();

    for _ in 0..eaten {
        result.extend([iter.next().unwrap()]);
    }

    Ok(result)
}

#[derive(Debug)]
struct ExprError {
    pub span: Span,
    pub kind: ExprErrorKind,
}

impl ExprError {
    fn new(span: Span, kind: ExprErrorKind) -> Self {
        Self { span, kind }
    }

    fn into_compile_error(self) -> TokenStream {
        error!(
            self.span,
            "{}",
            match self.kind {
                ExprErrorKind::ExpectedExpression => "expected expression, found {other}",
                ExprErrorKind::ExpectedOperand => "expected expression operand, found {other}",
                ExprErrorKind::UnclosedClosureParameters => "unclosed closure parameter",
                ExprErrorKind::UnclosedGenerics => "unclosed expression generics",
            }
        )
    }
}

impl From<ExprError> for TokenStream {
    fn from(value: ExprError) -> Self {
        value.into_compile_error()
    }
}

struct ExprScanner<'a> {
    tokens: &'a [TokenTree],
    index: usize,
    angle_depth: usize,
    closure_parameters: bool,
    expect_operand: bool,
    last_span: Span,
}

impl<'a> ExprScanner<'a> {
    fn new(tokens: &'a [TokenTree]) -> Self {
        Self {
            tokens,
            index: 0,
            angle_depth: 0,
            closure_parameters: false,
            expect_operand: true,
            last_span: Span::call_site(),
        }
    }

    fn scan(&mut self) -> Result<usize, ExprError> {
        while let Some(token) = self.peek() {
            if self.angle_depth == 0 && !self.closure_parameters && Self::is_terminator(token) {
                break;
            }

            if self.is_closure_open() {
                self.eat_closure_open()?;
                continue;
            }

            if self.is_angle_open() {
                self.angle_depth += 1;
                self.eat();
                self.expect_operand = true;
                continue;
            }

            if self.is_angle_close() {
                if self.angle_depth > 0 {
                    self.angle_depth -= 1;
                }

                self.eat();
                self.expect_operand = false;
                continue;
            }

            if self.peek_is_ident("move") && self.peek_is_punct_n(1, '|') {
                self.eat();
                self.eat_closure_open()?;
                continue;
            }

            self.eat_regular();
        }

        if self.angle_depth != 0 {
            return Err(ExprError::new(
                self.last_span,
                ExprErrorKind::UnclosedGenerics,
            ));
        }

        if self.closure_parameters {
            return Err(ExprError::new(
                self.last_span,
                ExprErrorKind::UnclosedClosureParameters,
            ));
        }

        if self.index == 0 {
            return Err(ExprError::new(
                self.peek()
                    .map(TokenTree::span)
                    .unwrap_or_else(Span::call_site),
                ExprErrorKind::ExpectedExpression,
            ));
        }

        if self.expect_operand {
            return Err(ExprError::new(
                self.last_span,
                ExprErrorKind::ExpectedOperand,
            ));
        }

        Ok(self.index)
    }

    fn peek(&self) -> Option<&'a TokenTree> {
        self.tokens.get(self.index)
    }

    fn peek_n(&self, n: usize) -> Option<&'a TokenTree> {
        self.tokens.get(self.index + n)
    }

    fn peek_is_ident(&self, expected: &str) -> bool {
        self.peek().is_some_and(|token| is_ident(token, expected))
    }

    fn peek_is_punct(&self, expected: char) -> bool {
        self.peek()
            .is_some_and(|token| is_punct(token, expected, None))
    }

    fn peek_is_punct_n(&self, n: usize, expected: char) -> bool {
        self.peek_n(n)
            .is_some_and(|token| is_punct(token, expected, None))
    }

    fn eat(&mut self) {
        if let Some(token) = self.peek() {
            self.last_span = token.span();
            self.index += 1;
        }
    }

    fn eat_regular(&mut self) {
        let Some(token) = self.peek() else {
            return;
        };

        match token {
            TokenTree::Group(group) => {
                self.expect_operand = false;
                let _ = group.delimiter();
            }

            TokenTree::Ident(ident) => {
                let name = ident.to_string();

                self.expect_operand = matches!(
                    name.as_str(),
                    "return" | "break" | "yield" | "async" | "unsafe" | "try" | "const"
                );
            }

            TokenTree::Literal(_) => {
                self.expect_operand = false;
            }

            TokenTree::Punct(punct) => match punct.as_char() {
                '<' | '>' if self.is_shift_or_comparison() => {
                    self.eat_compound_operator();
                    self.expect_operand = true;
                    return;
                }

                '=' | '+' | '-' | '*' | '/' | '%' | '^' | '&' | '|' | '!' | ':' | '.' => {
                    self.expect_operand = true;
                }

                '\'' => {
                    self.expect_operand = true;
                }

                _ => {}
            },
        }

        self.eat();
    }

    fn is_terminator(token: &TokenTree) -> bool {
        is_punct(token, ',', None) || is_punct(token, ';', None)
    }

    fn is_angle_open(&self) -> bool {
        if !self.peek_is_punct('<') {
            return false;
        }

        if self.angle_depth > 0 {
            return self.previous_can_start_generic();
        }

        if self.is_turbofish() {
            return true;
        }

        if self.index == 0 {
            return self.find_qualified_path_end().is_some();
        }

        self.find_generic_path_end().is_some()
    }

    fn previous_can_start_generic(&self) -> bool {
        match self.tokens.get(self.index.wrapping_sub(1)) {
            Some(TokenTree::Ident(_)) => true,
            Some(token) if is_punct(token, '>', None) => true,
            _ => false,
        }
    }

    fn is_turbofish(&self) -> bool {
        if self.index < 2 {
            return false;
        }

        is_punct(&self.tokens[self.index - 2], ':', None)
            && is_punct(&self.tokens[self.index - 1], ':', None)
    }

    fn is_angle_close(&self) -> bool {
        if !self.peek_is_punct('>') {
            return false;
        }

        if self.peek_n(1).is_some_and(|token| {
            is_punct(token, '=', None)
                && self
                    .peek()
                    .is_some_and(|first| is_punct(first, '>', Some(Spacing::Joint)))
        }) {
            return false;
        }

        self.angle_depth > 0
    }

    fn find_qualified_path_end(&self) -> Option<usize> {
        self.find_matching_angle().filter(|&end| {
            self.tokens
                .get(end + 1)
                .is_some_and(|token| is_punct(token, ':', None))
                && self
                    .tokens
                    .get(end + 2)
                    .is_some_and(|token| is_punct(token, ':', None))
        })
    }

    fn find_generic_path_end(&self) -> Option<usize> {
        self.find_matching_angle().filter(|&end| {
            matches!(
                self.tokens.get(end + 1),
                Some(TokenTree::Group(group))
                    if group.delimiter() == Delimiter::Brace
            ) || (self
                .tokens
                .get(end + 1)
                .is_some_and(|token| is_punct(token, ':', None))
                && self
                    .tokens
                    .get(end + 2)
                    .is_some_and(|token| is_punct(token, ':', None)))
        })
    }

    fn find_matching_angle(&self) -> Option<usize> {
        let mut depth = 0usize;

        for (index, token) in self.tokens.iter().enumerate().skip(self.index) {
            if is_punct(token, '<', None) {
                depth += 1;
            } else if is_punct(token, '>', None) {
                if self.tokens.get(index + 1).is_some_and(|next| {
                    is_punct(next, '=', None) && is_punct(token, '>', Some(Spacing::Joint))
                }) {
                    continue;
                }

                depth -= 1;

                if depth == 0 {
                    return Some(index);
                }
            }
        }

        None
    }

    fn is_shift_or_comparison(&self) -> bool {
        let (Some(first), Some(second)) = (self.peek(), self.peek_n(1)) else {
            return false;
        };

        if !matches!(
            first,
            TokenTree::Punct(p) if p.spacing() == Spacing::Joint
        ) {
            return false;
        }

        let chars = [('<', '<'), ('>', '>'), ('<', '='), ('>', '=')];

        chars
            .iter()
            .any(|&(a, b)| is_punct(first, a, None) && is_punct(second, b, None))
    }

    fn eat_compound_operator(&mut self) {
        let Some(first) = self.peek() else {
            return;
        };

        let Some(second) = self.peek_n(1) else {
            self.eat();
            return;
        };

        let (TokenTree::Punct(first_punct), TokenTree::Punct(second_punct)) = (first, second)
        else {
            self.eat();
            return;
        };

        let first_char = first_punct.as_char();
        let second_char = second_punct.as_char();
        let second_spacing = second_punct.spacing();

        self.eat();
        self.eat();

        if first_char == second_char
            && matches!(first_char, '<' | '>')
            && self
                .peek()
                .is_some_and(|token| is_punct(token, '=', None) && second_spacing == Spacing::Joint)
        {
            self.eat();
        }
    }

    fn is_closure_open(&self) -> bool {
        if !self.peek_is_punct('|') || !self.expect_operand {
            return false;
        }

        if self.peek_is_punct_n(1, '|') {
            return true;
        }

        self.find_closure_end().is_some() || self.index == 0
    }

    fn find_closure_end(&self) -> Option<usize> {
        (self.index + 1..self.tokens.len()).find(|&index| is_punct(&self.tokens[index], '|', None))
    }

    fn eat_closure_open(&mut self) -> Result<(), ExprError> {
        let span = self
            .peek()
            .map(TokenTree::span)
            .unwrap_or_else(Span::call_site);

        self.eat();

        if self.peek_is_punct('|') {
            self.eat();
            self.expect_operand = true;
            return Ok(());
        }

        let Some(end) = self.find_closure_end() else {
            return Err(ExprError::new(
                span,
                ExprErrorKind::UnclosedClosureParameters,
            ));
        };

        while self.index <= end {
            self.eat();
        }

        self.expect_operand = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;
    use core::str::FromStr;
    use proc_macro::TokenStream;

    fn extract(input: &str) -> (String, String) {
        let stream = TokenStream::from_str(input).unwrap();
        let mut iter = stream.into_iter();

        let expr = extract_expr(&mut iter).unwrap();
        let rest: TokenStream = iter.collect();

        (expr.to_string(), rest.to_string())
    }

    fn extract_fails(input: &str) {
        let stream = TokenStream::from_str(input).unwrap();
        let mut iter = stream.into_iter();

        assert!(
            extract_expr(&mut iter).is_err(),
            "expected extraction to fail for: {input}"
        );
    }

    #[test]
    fn comparisons() {
        assert_eq!(extract("a < b, next").1, ", next");

        assert_eq!(extract("a <= b, next").1, ", next");

        assert_eq!(extract("a >= b, next").1, ", next");
    }

    #[test]
    fn shifts() {
        assert_eq!(extract("a << b, next").1, ", next");

        assert_eq!(extract("a >> b, next").1, ", next");

        assert_eq!(extract("a <<= b, next").1, ", next");

        assert_eq!(extract("a >>= b, next").1, ", next");
    }

    #[test]
    fn generics() {
        assert_eq!(extract("foo::<Bar>(), next").1, ", next");

        assert_eq!(extract("foo::<Vec<Vec<T>>>(), next").1, ", next");

        assert_eq!(extract("<Self as Add>::add(a, b), next").1, ", next");
    }

    #[test]
    fn closures() {
        assert_eq!(extract("|a, b| a + b, next").1, ", next");

        assert_eq!(extract("move |a, b| a + b, next").1, ", next");

        assert_eq!(extract("|| foo(), next").1, ", next");

        assert_eq!(extract("a || b, next").1, ", next");

        assert_eq!(extract("|f: fn(i32) -> i32, x| f(x), next").1, ", next");

        assert_eq!(extract("|x: (i32, i32), y| x.0 + y, next").1, ", next");
    }

    #[test]
    fn bitwise_or() {
        assert_eq!(extract("a | b, next").1, ", next");

        assert_eq!(extract("a | b | c, next").1, ", next");

        assert_eq!(extract("a |= b, next").1, ", next");
    }

    #[test]
    fn boolean_or() {
        assert_eq!(extract("a || b, next").1, ", next");

        assert_eq!(extract("a || b || c, next").1, ", next");
    }

    #[test]
    fn nested_groups() {
        assert_eq!(extract("foo(a, b), next").1, ", next");

        assert_eq!(extract("{ let a = 1; a }, next").1, ", next");
    }

    #[test]
    fn qualified_paths() {
        assert_eq!(extract("<Self as Add>::add(a, b), next").1, ", next");

        assert_eq!(
            extract("<T as Iterator>::Item::default(), next").1,
            ", next"
        );

        assert_eq!(
            extract("<Vec<T> as IntoIterator>::into_iter(x), next").1,
            ", next"
        );
    }

    #[test]
    fn turbofish() {
        assert_eq!(extract("foo::<A, B, C>(), next").1, ", next");

        assert_eq!(extract("foo::<Vec<(A, B)>>(), next").1, ", next");

        assert_eq!(extract("foo::<{ 1 + 2 }>(), next").1, ", next");

        assert_eq!(extract("foo::<T>::bar(), next").1, ", next");
    }

    #[test]
    fn nested_closures() {
        assert_eq!(extract("|x| |y| x + y, next").1, ", next");

        assert_eq!(extract("move |x| move |y| x + y, next").1, ", next");

        assert_eq!(extract("|x: fn(i32) -> i32| x(1), next").1, ", next");

        assert_eq!(
            extract("|| { let f = |x, y| x + y; f(1, 2) }, next").1,
            ", next"
        );
    }

    #[test]
    fn comparisons_and_generics() {
        assert_eq!(extract("foo::<T>() < bar, next").1, ", next");

        assert_eq!(extract("foo::<T>() > bar, next").1, ", next");

        assert_eq!(extract("foo::<T>() >= bar, next").1, ", next");

        assert_eq!(extract("a << b > c, next").1, ", next");

        assert_eq!(extract("a < b >> c, next").1, ", next");
    }

    #[test]
    fn closure_with_generics() {
        assert_eq!(extract("|x| foo::<A, B>(x), next").1, ", next");

        assert_eq!(extract("move |x: Vec<T>| x.into_iter(), next").1, ", next");

        assert_eq!(extract("|x: &mut Vec<Vec<T>>| x.len(), next").1, ", next");
    }

    #[test]
    fn expression_terminators() {
        assert_eq!(extract("if a { b } else { c }, next").1, ", next");

        assert_eq!(extract("match x { A => 1, B => 2 }, next").1, ", next");

        assert_eq!(extract("loop { break 42 }, next").1, ", next");

        assert_eq!(extract("async { foo().await }, next").1, ", next");
    }

    #[test]
    fn const_generics() {
        assert_eq!(extract("foo::<{ 1 << 2 }, Vec<T>>(), next").1, ", next");
    }

    #[test]
    fn deeply_nested_generics() {
        assert_eq!(extract("foo::<A<B<C<D<E>>>>>>(), next").1, ", next");

        assert_eq!(extract("foo::<[Vec<T>; 3]>(), next").1, ", next");

        assert_eq!(extract("foo::<&'a mut [T]>(), next").1, ", next");
    }

    #[test]
    fn macros() {
        assert_eq!(extract("vec![1, 2, 3], next").1, ", next");

        assert_eq!(extract("some_macro!(a, b; c), next").1, ", next");

        assert_eq!(extract("format_args!(\"{}\", value), next").1, ", next");
    }

    #[test]
    fn dereferencing() {
        assert_eq!(extract("*ptr, next").1, ", next");

        assert_eq!(extract("**ptr, next").1, ", next");

        assert_eq!(extract("*foo.bar, next").1, ", next");

        assert_eq!(extract("a * b, next").1, ", next");

        assert_eq!(extract("a * *b, next").1, ", next");

        assert_eq!(extract("a * b * c, next").1, ", next");
    }

    #[test]
    fn references() {
        assert_eq!(extract("&value, next").1, ", next");

        assert_eq!(extract("&mut value, next").1, ", next");

        assert_eq!(extract("&*ptr, next").1, ", next");

        assert_eq!(extract("&raw const value, next").1, ", next");

        assert_eq!(extract("&raw mut value, next").1, ", next");
    }

    #[test]
    fn raw_pointers() {
        assert_eq!(extract("|x: *const T| *x, next").1, ", next");

        assert_eq!(extract("|x: *mut T| *x = value, next").1, ", next");

        assert_eq!(extract("core::ptr::addr_of!(*ptr), next").1, ", next");
    }

    #[test]
    fn invalid_expressions() {
        extract_fails("");
        extract_fails("foo +");
        extract_fails("foo::<");
        extract_fails("|x, y");
        extract_fails("foo *");
    }
}
