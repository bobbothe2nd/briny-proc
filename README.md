# `briny-proc`

Procedural macros are a very powerful tool, but parsing isn't fun and Syn can be expensive. For crates where Syn brings unnecessary bloat, you can use `briny-proc` instead.

## Usage

While not offering as much parsing support as Syn, the API is limited yet thoroughly tested.

```rust
use std::str::FromStr;
use briny_proc::expr::extract_expr;
use proc_macro2::TokenStream;

let rs_expr = "a + b == c";

let mut iter_expr = TokenStream::from_str(rs_expr).unwrap().into_iter();
let parsed_expr = extract_expr(&mut iter_expr).unwrap();

assert!(iter_expr.collect::<TokenStream>().is_empty());
assert_eq!(parsed_expr.to_string(), rs_expr);
```

## Dependencies

`briny-proc` does depend on `proc-macro2` to bring procedural macro utilities to non-`proc-macro` libraries.
