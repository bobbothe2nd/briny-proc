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
        use $crate::_core::{iter::Extend, convert::Into};

        let msg = $crate::_alloc::format!($($args)*);

        let mut tokens = $crate::_proc_macro2::TokenStream::new();

        tokens.extend([
            $crate::tok::punct(':', $crate::_proc_macro2::Spacing::Joint, ::core::option::Option::None),
            $crate::tok::punct(':', $crate::_proc_macro2::Spacing::Alone, ::core::option::Option::None),
            $crate::tok::ident("core", $span),
            $crate::tok::punct(':', $crate::_proc_macro2::Spacing::Joint, ::core::option::Option::None),
            $crate::tok::punct(':', $crate::_proc_macro2::Spacing::Alone, ::core::option::Option::None),
            $crate::tok::ident("compile_error", $span),
            $crate::tok::punct('!', $crate::_proc_macro2::Spacing::Alone, ::core::option::Option::None),
        ]);

        let args = $crate::_proc_macro2::TokenStream::from($crate::_proc_macro2::TokenTree::Literal($crate::_proc_macro2::Literal::string(&msg)));

        tokens.extend([$crate::_proc_macro2::TokenTree::Group($crate::_proc_macro2::Group::new($crate::_proc_macro2::Delimiter::Brace, args))]);

        tokens.into()
    }};
}
