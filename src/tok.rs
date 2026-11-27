use proc_macro::{Ident, Punct, Spacing, Span, TokenStream, TokenTree};

use crate::error;

pub fn ident(name: &str, span: impl Into<Span>) -> TokenTree {
    TokenTree::Ident(Ident::new(name, span.into()))
}

pub fn is_ident(token: &TokenTree, expected: &str) -> bool {
    matches!(
        token,
        TokenTree::Ident(ident) if ident == expected
    )
}

pub fn expect_ident(token: &TokenTree, expected: &str) -> Result<(), TokenStream> {
    if is_ident(token, expected) {
        Ok(())
    } else {
        Err(error!(token.span(), "expected `{expected}`, found {token}"))
    }
}

pub fn punct(ch: char, spacing: impl Into<Spacing>, span: Option<Span>) -> TokenTree {
    let mut punct = TokenTree::Punct(Punct::new(ch, spacing.into()));

    if let Some(span) = span {
        punct.set_span(span);
    }

    punct
}

pub fn is_punct(token: &TokenTree, ch: char, spacing: Option<Spacing>) -> bool {
    matches!(
        token,
        TokenTree::Punct(punct) if punct.as_char() == ch
            && spacing.is_none_or(|spacing| spacing == punct.spacing())
    )
}

pub fn expect_punct(
    token: &TokenTree,
    ch: char,
    spacing: Option<Spacing>,
) -> Result<(), TokenStream> {
    if is_punct(token, ch, spacing) {
        Ok(())
    } else {
        Err(error!(token.span(), "expected `{ch}`, found {token}"))
    }
}
