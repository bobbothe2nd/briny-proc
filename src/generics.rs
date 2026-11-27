use core::iter::Peekable;
use proc_macro::{Delimiter, Ident, Spacing, Span, TokenStream, TokenTree};

use crate::{
    error,
    tok::{expect_punct, is_ident, is_punct, punct},
};

/// Extracts generics into usable groups.
///
/// # Returns
///
/// A tuple containing:
///
/// 1. the contents of the angle group
/// 2. generics usable in an `impl` (contents without defaults)
/// 3. generic arguments inserted as part of a type (contents without defaults, traits, `const` keywords, or type hints)
pub fn extract_generics<I>(
    iter: &mut Peekable<I>,
) -> Option<(TokenStream, TokenStream, TokenStream)>
where
    I: Iterator<Item = TokenTree>,
{
    if !matches!(iter.peek(), Some(token) if is_punct(token, '<', None)) {
        return None;
    }

    iter.next()?;

    let mut original = TokenStream::new();
    let mut params = TokenStream::new();
    let mut args = TokenStream::new();

    let left_angle = punct('<', Spacing::Alone, None);

    original.extend([left_angle.clone()]);
    params.extend([left_angle.clone()]);
    args.extend([left_angle]);

    let mut first = true;

    loop {
        if matches!(iter.peek(), Some(token) if is_punct(token, '>', None)) {
            iter.next()?;

            let right_angle = punct('>', Spacing::Alone, None);

            original.extend([right_angle.clone()]);
            params.extend([right_angle.clone()]);
            args.extend([right_angle]);

            return Some((original, params, args));
        }

        if !first {
            let comma = punct(',', Spacing::Alone, None);

            original.extend([comma.clone()]);
            params.extend([comma.clone()]);
            args.extend([comma]);
        }

        first = false;

        match iter.next()? {
            token if is_punct(&token, '\'', None) => {
                let name = match iter.next()? {
                    TokenTree::Ident(name) => name,
                    _ => return None,
                };

                original.extend([token.clone(), TokenTree::Ident(name.clone())]);
                params.extend([token, TokenTree::Ident(name.clone())]);
                args.extend([punct('\'', Spacing::Joint, None), TokenTree::Ident(name)]);

                copy_parameter_tail(iter, &mut original, &mut params)?;
            }

            token if is_ident(&token, "const") => {
                let name = match iter.next()? {
                    TokenTree::Ident(name) => name,
                    _ => return None,
                };

                original.extend([token.clone(), TokenTree::Ident(name.clone())]);
                params.extend([token, TokenTree::Ident(name.clone())]);
                args.extend([TokenTree::Ident(name)]);

                copy_parameter_tail(iter, &mut original, &mut params)?;
            }

            TokenTree::Ident(name) => {
                original.extend([TokenTree::Ident(name.clone())]);
                params.extend([TokenTree::Ident(name.clone())]);
                args.extend([TokenTree::Ident(name)]);

                copy_parameter_tail(iter, &mut original, &mut params)?;
            }

            _ => return None,
        }

        match iter.peek() {
            Some(token) if is_punct(token, ',', None) => {
                iter.next()?;
            }

            Some(token) if is_punct(token, '>', None) => {}

            _ => return None,
        }
    }
}

fn copy_parameter_tail<I>(
    iter: &mut Peekable<I>,
    original: &mut TokenStream,
    impl_generics: &mut TokenStream,
) -> Option<()>
where
    I: Iterator<Item = TokenTree>,
{
    let mut depth = 0usize;
    let mut has_default = false;

    loop {
        let token = iter.peek()?;

        if is_punct(token, '<', None) {
            depth += 1;

            let token = iter.next()?;
            original.extend([token.clone()]);

            if !has_default {
                impl_generics.extend([token]);
            }
        } else if is_punct(token, '>', None) {
            if depth == 0 {
                return Some(());
            }

            depth -= 1;

            let token = iter.next()?;
            original.extend([token.clone()]);

            if !has_default {
                impl_generics.extend([token]);
            }
        } else if is_punct(token, ',', None) && depth == 0 {
            return Some(());
        } else if is_punct(token, '=', None) && depth == 0 {
            has_default = true;

            original.extend([iter.next()?]);
        } else {
            let token = iter.next()?;

            original.extend([token.clone()]);

            if !has_default {
                impl_generics.extend([token]);
            }
        }
    }
}

/// Extracts the exact contents contained within an angle group (e.g. `<A, B, C>`).
pub fn extract_angle_group<I>(iter: &mut I) -> Option<TokenStream>
where
    I: Iterator<Item = TokenTree>,
{
    let mut depth = 1usize;
    let mut tokens = TokenStream::from(punct('<', Spacing::Alone, None));

    for token in iter {
        if is_punct(&token, '<', None) {
            depth += 1;
        } else if is_punct(&token, '>', None) {
            depth -= 1;
        }

        tokens.extend([token]);

        if depth == 0 {
            return Some(tokens);
        }
    }

    None
}

/// Extracts the full `where`, assuming the `where` keyword has not yet been consumed.
///
/// If the next keyword isn't `where`, returns `None`.
pub fn extract_where_clause<I>(tokens: &mut Peekable<I>) -> Option<TokenStream>
where
    I: Iterator<Item = TokenTree>,
{
    if !matches!(tokens.peek(), Some(token) if is_ident(token, "where")) {
        return None;
    }

    let mut where_tokens = TokenStream::from(tokens.next()?);
    let mut depth = 0usize;

    while let Some(token) = tokens.peek() {
        if is_punct(token, '<', None) {
            depth += 1;
        } else if is_punct(token, '>', None) && depth > 0 {
            depth -= 1;
        } else if depth == 0 {
            match token {
                TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => break,
                _ if is_punct(token, ';', None) => break,
                _ => {}
            }
        }

        where_tokens.extend([tokens.next()?]);
    }

    Some(where_tokens)
}

/// Parses a trait (or type) path into the imported item (as an identifer) and fully qualified path.
pub fn parse_path<I>(tokens: &mut Peekable<I>) -> Result<(TokenStream, Ident), TokenStream>
where
    I: Iterator<Item = TokenTree>,
{
    let Some(TokenTree::Ident(mut current)) = tokens.next() else {
        return Err(error!(
            tokens
                .peek()
                .map(TokenTree::span)
                .unwrap_or(Span::call_site()),
            "expected trait path after `impl`"
        ));
    };

    let mut path = TokenStream::new();

    while matches!(tokens.peek(), Some(token) if is_punct(token, ':', None)) {
        let colon = tokens.next().unwrap();

        let Some(second_colon) = tokens.next() else {
            return Err(error!(colon.span(), "expected `:` in trait path"));
        };

        expect_punct(&second_colon, ':', None)?;

        let Some(segment) = tokens.next() else {
            return Err(error!(
                second_colon.span(),
                "expected identifier after `::`"
            ));
        };

        let TokenTree::Ident(segment) = segment else {
            return Err(error!(
                second_colon.span(),
                "expected identifier after `::`"
            ));
        };

        path.extend([TokenTree::Ident(current), colon, second_colon]);

        current = segment;
    }

    Ok((path, current))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::{string::ToString, vec, vec::Vec};
    use core::str::FromStr;

    fn tokens(input: &str) -> TokenStream {
        TokenStream::from_str(input).unwrap()
    }

    #[test]
    fn extract_generics_returns_none_without_angle_bracket() {
        let mut iter = tokens("T U").into_iter().peekable();

        assert!(extract_generics(&mut iter).is_none());
        assert_eq!(iter.next().unwrap().to_string(), "T");
    }

    #[test]
    fn extract_generics_with_type_parameter() {
        let mut iter = tokens("<T>").into_iter().peekable();

        let (original, params, args) = extract_generics(&mut iter).unwrap();

        assert_eq!(original.to_string(), "< T >");
        assert_eq!(params.to_string(), "< T >");
        assert_eq!(args.to_string(), "< T >");
        assert!(iter.next().is_none());
    }

    #[test]
    fn extract_generics_with_multiple_parameters() {
        let mut iter = tokens("<T, U, V>").into_iter().peekable();

        let (original, params, args) = extract_generics(&mut iter).unwrap();

        assert_eq!(original.to_string(), "< T , U , V >");
        assert_eq!(params.to_string(), "< T , U , V >");
        assert_eq!(args.to_string(), "< T , U , V >");
    }

    #[test]
    fn extract_generics_with_lifetime() {
        let mut iter = tokens("<'a>").into_iter().peekable();

        let (original, params, args) = extract_generics(&mut iter).unwrap();

        assert_eq!(original.to_string(), "< 'a >");
        assert_eq!(params.to_string(), "< 'a >");
        assert_eq!(args.to_string(), "< 'a >");
    }

    #[test]
    fn extract_generics_with_const_parameter() {
        let mut iter = tokens("<const N: usize>").into_iter().peekable();

        let (original, params, args) = extract_generics(&mut iter).unwrap();

        assert_eq!(original.to_string(), "< const N : usize >");
        assert_eq!(params.to_string(), "< const N : usize >");
        assert_eq!(args.to_string(), "< N >");
    }

    #[test]
    fn extract_generics_with_default_type() {
        let mut iter = tokens("<T = String>").into_iter().peekable();

        let (original, params, args) = extract_generics(&mut iter).unwrap();

        assert_eq!(original.to_string(), "< T = String >");
        assert_eq!(params.to_string(), "< T >");
        assert_eq!(args.to_string(), "< T >");
    }

    #[test]
    fn extract_generics_with_multiple_defaults() {
        let mut iter = tokens("<T = String, U = Vec<T>>").into_iter().peekable();

        let (original, params, args) = extract_generics(&mut iter).unwrap();

        assert_eq!(original.to_string(), "< T = String , U = Vec < T >>");
        assert_eq!(params.to_string(), "< T , U >");
        assert_eq!(args.to_string(), "< T , U >");
    }

    #[test]
    fn extract_generics_with_nested_bounds() {
        let mut iter = tokens("<T: Iterator<Item = U>, U>").into_iter().peekable();

        let (original, params, args) = extract_generics(&mut iter).unwrap();

        assert_eq!(original.to_string(), "< T : Iterator < Item = U >, U >");
        assert_eq!(params.to_string(), "< T : Iterator < Item = U >, U >");
        assert_eq!(args.to_string(), "< T , U >");
    }

    #[test]
    fn extract_generics_preserves_remaining_tokens() {
        let mut iter = tokens("<T> struct Foo;").into_iter().peekable();

        extract_generics(&mut iter).unwrap();

        assert_eq!(
            iter.map(|token| token.to_string()).collect::<Vec<_>>(),
            vec!["struct", "Foo", ";"]
        );
    }

    #[test]
    fn extract_generics_rejects_invalid_parameter() {
        let mut iter = tokens("<123>").into_iter().peekable();

        assert!(extract_generics(&mut iter).is_none());
    }

    #[test]
    fn extract_generics_rejects_unclosed_generics() {
        let mut iter = tokens("<T").into_iter().peekable();

        assert!(extract_generics(&mut iter).is_none());
    }

    #[test]
    fn extract_angle_group_with_nested_generics() {
        let mut iter = tokens("<Vec<Vec<T>>>").into_iter();

        assert_eq!(iter.next().unwrap().to_string(), "<");

        let result = extract_angle_group(&mut iter).unwrap();

        assert_eq!(result.to_string(), "< Vec < Vec < T >>>");
        assert!(iter.next().is_none());
    }

    #[test]
    fn extract_angle_group_with_multiple_nested_levels() {
        let mut iter = tokens("<A<B<C<D>>>>").into_iter();

        assert_eq!(iter.next().unwrap().to_string(), "<");

        let result = extract_angle_group(&mut iter).unwrap();

        assert_eq!(result.to_string(), "< A < B < C < D >>>>");
        assert!(iter.next().is_none());
    }

    #[test]
    fn extract_angle_group_without_closing_bracket() {
        let mut iter = tokens("A<B<C>").into_iter();

        assert!(extract_angle_group(&mut iter).is_none());
    }

    #[test]
    fn extract_angle_group_with_empty_group() {
        let mut iter = tokens(">").into_iter();

        let result = extract_angle_group(&mut iter).unwrap();

        assert_eq!(result.to_string(), "< >");
    }

    #[test]
    fn extract_angle_group_preserves_remaining_tokens() {
        let mut iter = tokens("<T: Iterator<Item = U>> for Foo").into_iter();

        iter.next();

        let result = extract_angle_group(&mut iter).unwrap();

        assert_eq!(result.to_string(), "< T : Iterator < Item = U >>");

        assert_eq!(iter.next().unwrap().to_string(), "for");
        assert_eq!(iter.next().unwrap().to_string(), "Foo");
    }

    #[test]
    fn extract_where_clause_with_simple_bound() {
        let mut iter = tokens("where T: Clone {}").into_iter().peekable();

        let result = extract_where_clause(&mut iter).unwrap();

        assert_eq!(result.to_string(), "where T : Clone");
        assert_eq!(iter.next().unwrap().to_string(), "{ }");
    }

    #[test]
    fn extract_where_clause_with_multiple_bounds() {
        let mut iter = tokens("where T: Clone + Send, U: Copy {}")
            .into_iter()
            .peekable();

        let result = extract_where_clause(&mut iter).unwrap();

        assert_eq!(result.to_string(), "where T : Clone + Send , U : Copy");
        assert_eq!(iter.next().unwrap().to_string(), "{ }");
    }

    #[test]
    fn extract_where_clause_with_nested_generics() {
        let mut iter = tokens("where T: Iterator<Item = Vec<U>> {}")
            .into_iter()
            .peekable();

        let result = extract_where_clause(&mut iter).unwrap();

        assert_eq!(result.to_string(), "where T : Iterator < Item = Vec < U >>");
        assert_eq!(iter.next().unwrap().to_string(), "{ }");
    }

    #[test]
    fn extract_where_clause_stops_at_semicolon() {
        let mut iter = tokens("where T: Clone;").into_iter().peekable();

        let result = extract_where_clause(&mut iter).unwrap();

        assert_eq!(result.to_string(), "where T : Clone");
        assert_eq!(iter.next().unwrap().to_string(), ";");
    }

    #[test]
    fn extract_where_clause_returns_none_without_where() {
        let mut iter = tokens("T: Clone {}").into_iter().peekable();

        assert!(extract_where_clause(&mut iter).is_none());
        assert_eq!(iter.peek().unwrap().to_string(), "T");
    }

    #[test]
    fn parse_path_with_single_segment() {
        let mut iter = tokens("Display for Foo").into_iter().peekable();

        let (path, last) = parse_path(&mut iter).unwrap();

        assert_eq!(path.to_string(), "");
        assert_eq!(last, "Display");
        assert_eq!(iter.next().unwrap().to_string(), "for");
    }

    #[test]
    fn parse_path_with_multiple_segments() {
        let mut iter = tokens("std::fmt::Display for Foo").into_iter().peekable();

        let (path, last) = parse_path(&mut iter).unwrap();

        assert_eq!(path.to_string(), "std :: fmt ::");
        assert_eq!(last, "Display");
        assert_eq!(iter.next().unwrap().to_string(), "for");
    }

    #[test]
    fn parse_path_with_nested_module_path() {
        let mut iter = tokens("crate::foo::bar::MyTrait").into_iter().peekable();

        let (path, last) = parse_path(&mut iter).unwrap();

        assert_eq!(path.to_string(), "crate :: foo :: bar ::");
        assert_eq!(last, "MyTrait");
        assert!(iter.next().is_none());
    }

    #[test]
    fn parse_path_rejects_empty_input() {
        let mut iter = TokenStream::new().into_iter().peekable();

        assert!(parse_path(&mut iter).is_err());
    }

    #[test]
    fn parse_path_rejects_non_identifier() {
        let mut iter = tokens("123").into_iter().peekable();

        assert!(parse_path(&mut iter).is_err());
    }

    #[test]
    fn parse_path_rejects_incomplete_separator() {
        let mut iter = tokens("std:").into_iter().peekable();

        assert!(parse_path(&mut iter).is_err());
    }

    #[test]
    fn parse_path_rejects_missing_segment() {
        let mut iter = tokens("std::").into_iter().peekable();

        assert!(parse_path(&mut iter).is_err());
    }
}
