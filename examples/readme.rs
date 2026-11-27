use std::str::FromStr;

use briny_proc::expr::extract_expr;
use proc_macro::TokenStream;

fn main() {
    let rs_expr = "a + b == c";

    let mut iter_expr = TokenStream::from_str(rs_expr).unwrap().into_iter();
    let parsed_expr = extract_expr(&mut iter_expr).unwrap();

    assert!(iter_expr.collect::<TokenStream>().is_empty());
    assert_eq!(parsed_expr.to_string(), rs_expr);
}
