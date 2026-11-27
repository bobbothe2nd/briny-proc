/// Unwraps a token stream or returns it if an error
#[macro_export]
macro_rules! try_stream {
    ($stream:expr) => {
        match $stream {
            Ok(stream) => stream,
            Err(stream) => return stream,
        }
    };
}

/// Generates a `compile_error!` invocation.
#[macro_export]
macro_rules! error {
    ($span:expr, $($args:tt)*) => {{
        use $crate::_core::iter::Extend;

        let msg = $crate::_alloc::format!($($args)*);

        let mut tokens = ::proc_macro::TokenStream::new();

        tokens.extend([
            $crate::tok::punct(':', ::proc_macro::Spacing::Joint, ::core::option::Option::None),
            $crate::tok::punct(':', ::proc_macro::Spacing::Alone, ::core::option::Option::None),
            $crate::tok::ident("core", $span),
            $crate::tok::punct(':', ::proc_macro::Spacing::Joint, ::core::option::Option::None),
            $crate::tok::punct(':', ::proc_macro::Spacing::Alone, ::core::option::Option::None),
            $crate::tok::ident("compile_error", $span),
            $crate::tok::punct('!', ::proc_macro::Spacing::Alone, ::core::option::Option::None),
        ]);

        let args = ::proc_macro::TokenStream::from(::proc_macro::TokenTree::Literal(::proc_macro::Literal::string(&msg)));

        tokens.extend([::proc_macro::TokenTree::Group(::proc_macro::Group::new(::proc_macro::Delimiter::Brace, args))]);

        tokens
    }};
}
