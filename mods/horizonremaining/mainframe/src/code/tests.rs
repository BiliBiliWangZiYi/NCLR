use super::*;

fn problems(src: &str, known: &str) -> Vec<String> {
    let mut lua = Lua::new(src.as_bytes());
    lua.lint(&known.split_whitespace().map(str::to_string).collect());
    lua.problems.iter().map(|p| format!("{} {}: {}", p.level, lua.line(p.start), p.text)).collect()
}
/// The answer at the `|`, as text.
fn at(src: &str, method: &str) -> String {
    let at = src.find('|').unwrap();
    let src = src.replacen('|', "", 1);
    let [line, col] = place(src.as_bytes(), at);
    shown(&call(method, &[Value::str(&src), Value::from(line), Value::from(col)]).unwrap().unwrap()[0])
}
fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => show_all(s),
        Value::Number(n) => n.to_string(),
        Value::Table(t) => {
            let one = |(k, v): &(Value, Value)| if matches!(k, Value::Number(_)) { shown(v) } else { format!("{}={}", shown(k), shown(v)) };
            format!("{{{}}}", t.iter().map(one).collect::<Vec<_>>().join(" "))
        }
        other => format!("{other:?}"),
    }
}

#[test]
fn every_program_there_is_has_no_errors() {
    // A Horizon mod package contains Rust and game resources, not the
    // repository's `lua/` directory. Check the programs actually embedded in
    // the ROM and shipped to computers instead.
    let mut seen = 0;
    for (path, contents) in crate::computers::machine::rom::rom() {
        if path.ends_with(".lua") {
            let src = contents;
            let lua = Lua::new(&src);
            let errors: Vec<_> = lua.problems.iter().map(|p| (lua.line(p.start), &p.text)).collect();
            assert!(errors.is_empty(), "{path:?} {errors:?}");
            // Formatting moves nothing but the spaces around lines.
            let after = formatted(&src, b"  ");
            let bare = |s: &[u8]| s.split(|&b| b == b'\n').map(|l| l.trim_ascii().to_vec()).collect::<Vec<_>>();
            assert_eq!(bare(&src), bare(&after), "{path:?}");
            assert_eq!(formatted(&after, b"  "), after, "{path:?}");
            seen += 1;
        }
    }
    assert_eq!(seen, 56, "embedded Lua program count changed");
}

#[test]
fn errors_say_what_is_wrong() {
    for (src, wanted) in [
        ("if x = 1 then end", "1: = gives a value: == compares"),
        ("if x then\nprint(1)\n", "2: Expected 'end' to close 'if' of line 1, but the file ends"),
        ("print('a", "1: This string has no closing quote"),
        ("local x = \nlocal y = 2", "2: Expected a value, but there's 'local'"),
        ("x != 2", "1: Not equal is ~= in Lua"),
        ("x += 2", "1: Lua has no +=: write x = x + 1"),
        ("end", "1: This 'end' closes nothing"),
        ("loacl x = 2", "1: 'loacl' isn't a word Lua knows here"),
        ("foo(1, 2", "1: Expected ')' to close '(' of line 1, but the file ends"),
        ("break", "1: There's no loop here to break"),
        ("return 1\nprint(2)", "2: Nothing can follow 'return' in its block"),
        ("local t = { 1, 2\nprint(t)", "2: Expected '}' to close '{' of line 1, but there's 'print'"),
    ] {
        assert_eq!(problems(src, "print x foo").iter().find(|p| p.starts_with('1')).map(|p| &p[2..]), Some(wanted), "{src}");
    }
    // One mistake doesn't hide the next one, nor make others up.
    let two = problems("local a = \nlocal function f()\n  a.\n  return a\nend\nx = = 2\nf()", "x");
    assert_eq!(two.iter().filter(|p| p.starts_with('1')).count(), 3, "{two:?}");
    // However deep or broken, it ends.
    for piece in ["(", "{", "function(", "if x then ", "x.", "[[", "-", "not ", "for ", "local ", "a[", "\"\\", "else ", "a,", "return "] {
        Lua::new(piece.repeat(5000).as_bytes()).lint(&HashSet::new());
        indents(piece.repeat(5000).as_bytes());
    }
}

#[test]
fn lint_finds_likely_mistakes() {
    let src = "local a, _b = 1\nlocal function f(x) return y end\npritn(f(term.wirte))\nnew = 2\nfs.mine = 1\nprint(fs.mine, new)\nlocal t = {}\nt.x = 1";
    assert_eq!(
        problems(src, "print term term.write fs fs.open"),
        [
            "3 1: 'a' is never used",
            "2 2: There's no 'y'",
            "2 3: There's no 'pritn': did you mean 'print'?",
            "2 3: term has no 'wirte': did you mean 'write'?",
            "3 4: 'new' is global: other programs see it too. 'local' keeps it here",
        ]
    );
    assert!(problems("for i = 1, 2 do end function print() end local x; repeat local y = x until y", "print").is_empty());
}

#[test]
fn completion_knows_where_it_is() {
    let names = at("local one, two = 1\ndo local three = 3 end\nlocal function four(a, b) lo| end\nlocal five", "lua_at");
    assert_eq!(names, "{kind=name prefix=lo items={{name=b} {name=a} {name=four params=a, b} {name=two} {name=one}}}");
    // In code that isn't whole, and not of what comes later.
    assert_eq!(at("local t = { x = 1, f = function(a) end }\nt.|\nlocal z = 1", "lua_at"),
        "{kind=field prefix= items={{name=x line=1 col=12} {name=f params=a line=1 col=19}}}");
    assert_eq!(at("local t = term\nt.wr|", "lua_at"), "{kind=field prefix=wr path=term items={}}");
    assert_eq!(at("local m = require('lib.m')\nm.a.b|", "lua_at"), "{kind=field prefix=b path=a module=lib.m items={}}");
    assert_eq!(at("local m = require('lib/|", "lua_at").split(" call").next().unwrap(), "{kind=module prefix=lib/");
    for none in ["-- wor|", "local na|", "local a, na|", "x = 'wor|'", "x = 12|", "for na|", "--[[ a\n wor| ]]", "function na|"] {
        assert!(at(none, "lua_at").starts_with("{kind=none"), "{none}: {}", at(none, "lua_at"));
    }
    // The call it's in, and which argument.
    assert!(at("local function f(a, b) end\nf(1, g(2), |", "lua_at").ends_with("call={label=f params=a, b arg=3}}"));
    assert!(at("fs.open('x', |)", "lua_at").ends_with("call={label=fs.open path=fs.open arg=2}}"));
}

#[test]
fn names_lead_to_where_they_are_defined() {
    assert_eq!(at("local x = 1\ndo local x = 2 print(x) end\nx = x| + 1", "lua_name"), "{name=x at={1 6} uses={{1 6} {3 0} {3 4}}}");
    assert_eq!(at("local M = {}\nfunction M.go() end\nM.g|o()", "lua_name"), "{name=go at={2 11}}");
    assert_eq!(at("local m = require 'lib'\nm.sta|rt()", "lua_name"), "{name=start module=lib field=start}");
    assert_eq!(at("local m = require('li|b')", "lua_name"), "{module=lib}");
    assert_eq!(at("fs.op|en()", "lua_name"), "{name=open path=fs.open}");
    let out = shown(&call("lua_outline", &[Value::str("local M = { a = 1 }\nfunction M.b(x, ...) end\nfunction g() end\nreturn M")]).unwrap().unwrap()[0]);
    assert_eq!(out, "{exports={{name=a line=1 col=12} {name=b params=x, ... line=2 col=11}} globals={{name=g params= line=3 col=9}}}");
}

#[test]
fn formatting_sets_the_indents() {
    let src = "if a then\nfoo(function()\nx = {\n1,\n2 }\nend)\nelseif b or\nc then\n   -- why\nlocal s = [[ \n  as it is ]]\nelse\ny = 1 +\n2\nend\nrepeat z() until\nq";
    let want = "if a then\n  foo(function()\n    x = {\n      1,\n      2 }\n  end)\nelseif b or\n  c then\n  -- why\n  local s = [[ \n  as it is ]]\nelse\n  y = 1 +\n    2\nend\nrepeat z() until\nq";
    assert_eq!(show_all(&formatted(src.as_bytes(), b"  ")), want);
}

#[test]
fn wasm_text_is_built() {
    let bytes = crate::computers::machine::rom::rom()
        .iter()
        .find(|(path, _)| *path == "rom/examples/hello.wasm")
        .unwrap()
        .1
        .to_vec();
    let one = |m: &str, v: Value| call(m, &[v]).unwrap().unwrap();
    let text = wasmprinter::print_bytes(&bytes).unwrap();
    let Value::String(built) = one("wasm_build", Value::str(&text)).remove(0) else { panic!() };
    assert!(wasmprinter::print_bytes(built).unwrap() == text);
    assert_eq!(shown(&one("wasm_build", Value::str("(module\n  (func i32.cnst 1))"))[1]), "{line=2 col=8 text=unknown operator or unexpected token}");
    // What reads well and can't run has its line too.
    let wrong = "(module\n  (type (;0;) (func (result i32)))\n  (func (;0;) (type 0) (result i32)\n    i64.const 1\n  )\n)\n";
    let said = shown(&one("wasm_build", Value::str(wrong))[1]);
    assert!(said.starts_with("{line=") && said.contains("type mismatch"), "{said}");
}
