//! A shader links into the same WGSL text however many times it is compiled.
//!
//! Every `std` `HashMap` iterates in an order of its own, drawn afresh for each map, so a map's
//! order that reached the text would make each compilation of one shader — in one process as
//! much as in two — another text, and a driver's pipeline cache, keyed by that text, would miss.

use wesl::{
    CompileOptions, compile,
    resolver::{Router, StandardResolver, VirtualResolver},
    syntax::ModulePath,
};

/// How many times each shader is compiled: sixteen draws of a map's order over eight entries.
const RUNS: usize = 16;

/// The names a linked text declares with `keyword`, in its order: the word after each.
fn declared(text: &str, keyword: &str) -> Vec<String> {
    let mut words = text.split_whitespace();
    let mut names = Vec::new();
    while let Some(word) = words.next() {
        if word == keyword
            && let Some(name) = words.next()
        {
            names.push(
                name.chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect(),
            );
        }
    }
    names
}

#[test]
fn modules_are_linked_in_the_order_of_their_paths() {
    let modules = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let mut resolver = VirtualResolver::new();
    let mut main = String::new();
    for name in modules.iter().rev() {
        main.push_str(&format!("import package::{name}::f_{name};\n"));
    }
    main.push_str("@compute @workgroup_size(1) fn main() {");
    for name in modules.iter().rev() {
        main.push_str(&format!(" f_{name}();"));
    }
    main.push_str(" }\n");
    resolver.add_module("package::main".parse().unwrap(), main.into());
    for name in modules {
        resolver.add_module(
            format!("package::{name}").parse().unwrap(),
            format!("fn f_{name}() {{}}").into(),
        );
    }
    let main_path: ModulePath = "package::main".parse().unwrap();
    let options = CompileOptions::default();

    let first = compile(&main_path, &options, &resolver)
        .unwrap()
        .to_string();
    for _ in 1..RUNS {
        let again = compile(&main_path, &options, &resolver)
            .unwrap()
            .to_string();
        assert_eq!(again, first, "one shader linked into two texts");
    }

    let functions = declared(&first, "fn");
    assert_eq!(functions.len(), modules.len() + 1, "{first}");
    assert_eq!(functions[0], "main", "{first}");
    for (function, name) in functions[1..].iter().zip(modules) {
        assert!(
            function.ends_with(&format!("f_{name}")),
            "modules linked out of the order of their paths:\n{first}"
        );
    }
}

#[test]
fn constants_are_declared_in_the_order_of_their_names() {
    let constants = [
        "ALPHA", "BRAVO", "CHARLIE", "DELTA", "ECHO", "FOXTROT", "GOLF", "HOTEL",
    ];
    let main = format!(
        "import constants::{{{}}};\n@compute @workgroup_size(1) fn main() {{ let sum = {}; }}\n",
        constants.join(", "),
        constants.join(" + "),
    );
    let main_path: ModulePath = "package::main".parse().unwrap();
    let options = CompileOptions::default();
    // A resolver of its own for each compilation, as `Compiler::compile` makes one: the
    // constants' map is drawn afresh with it.
    let link = || {
        let mut module = VirtualResolver::new();
        module.add_module(main_path.clone(), main.clone().into());
        let mut standard = StandardResolver::new(".");
        for (value, name) in constants.iter().enumerate().rev() {
            standard.add_constant(*name, value as u32);
        }
        let mut router = Router::new();
        router.mount_resolver(ModulePath::new_root(), module);
        router.mount_fallback_resolver(standard);
        compile(&main_path, &options, &router).unwrap().to_string()
    };

    let first = link();
    for _ in 1..RUNS {
        assert_eq!(link(), first, "one shader linked into two texts");
    }

    let declarations = declared(&first, "const");
    let expected: Vec<String> = constants
        .iter()
        .map(|name| format!("constants_{name}"))
        .collect();
    assert_eq!(declarations, expected, "{first}");
}
