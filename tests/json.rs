use std::time;

use serde_derive::Deserialize;
use serde_json as json;

use crate::hay::{SHERLOCK, SHERLOCK_CRLF};
use crate::util::{Dir, TestCommand};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", content = "data")]
#[serde(rename_all = "snake_case")]
enum Message {
    Begin(Begin),
    End(End),
    Match(Match),
    Context(Context),
    Summary(Summary),
}

impl Message {
    fn unwrap_begin(&self) -> Begin {
        match *self {
            Message::Begin(ref x) => x.clone(),
            ref x => panic!("expected Message::Begin but got {x:?}"),
        }
    }

    fn unwrap_end(&self) -> End {
        match *self {
            Message::End(ref x) => x.clone(),
            ref x => panic!("expected Message::End but got {x:?}"),
        }
    }

    fn unwrap_match(&self) -> Match {
        match *self {
            Message::Match(ref x) => x.clone(),
            ref x => panic!("expected Message::Match but got {x:?}"),
        }
    }

    fn unwrap_context(&self) -> Context {
        match *self {
            Message::Context(ref x) => x.clone(),
            ref x => panic!("expected Message::Context but got {x:?}"),
        }
    }

    fn unwrap_summary(&self) -> Summary {
        match *self {
            Message::Summary(ref x) => x.clone(),
            ref x => panic!("expected Message::Summary but got {x:?}"),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Begin {
    path: Option<Data>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct End {
    path: Option<Data>,
    binary_offset: Option<u64>,
    stats: Stats,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Summary {
    elapsed_total: Duration,
    stats: Stats,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Match {
    path: Option<Data>,
    lines: Data,
    line_number: Option<u64>,
    absolute_offset: u64,
    submatches: Vec<SubMatch>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Context {
    path: Option<Data>,
    lines: Data,
    line_number: Option<u64>,
    absolute_offset: u64,
    submatches: Vec<SubMatch>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct SubMatch {
    #[serde(rename = "match")]
    m: Data,
    replacement: Option<Data>,
    start: usize,
    end: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
enum Data {
    Text { text: String },
    // This variant is used when the data isn't valid UTF-8. The bytes are
    // base64 encoded, so using a String here is OK.
    Bytes { bytes: String },
}

impl Data {
    fn text(s: &str) -> Data {
        Data::Text { text: s.to_string() }
    }
    fn bytes(s: &str) -> Data {
        Data::Bytes { bytes: s.to_string() }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Stats {
    elapsed: Duration,
    searches: u64,
    searches_with_match: u64,
    bytes_searched: u64,
    bytes_printed: u64,
    matched_lines: u64,
    matches: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Duration {
    #[serde(flatten)]
    duration: time::Duration,
    human: String,
}

/// Decode JSON Lines into a Vec<Message>. If there was an error decoding,
/// this function panics.
fn json_decode(jsonlines: &str) -> Vec<Message> {
    json::Deserializer::from_str(jsonlines)
        .into_iter()
        .collect::<Result<Vec<Message>, _>>()
        .unwrap()
}

rgtest!(basic, |dir: Dir, mut cmd: TestCommand| {
    dir.create("sherlock", SHERLOCK);
    cmd.arg("--json").arg("-B1").arg("Sherlock Holmes").arg("sherlock");

    let msgs = json_decode(&cmd.stdout());

    assert_eq!(
        msgs[0].unwrap_begin(),
        Begin { path: Some(Data::text("sherlock")) }
    );
    assert_eq!(
        msgs[1].unwrap_context(),
        Context {
            path: Some(Data::text("sherlock")),
            lines: Data::text(
                "Holmeses, success in the province of \
                 detective work must always\n",
            ),
            line_number: Some(2),
            absolute_offset: 65,
            submatches: vec![],
        }
    );
    assert_eq!(
        msgs[2].unwrap_match(),
        Match {
            path: Some(Data::text("sherlock")),
            lines: Data::text(
                "be, to a very large extent, the result of luck. \
                 Sherlock Holmes\n",
            ),
            line_number: Some(3),
            absolute_offset: 129,
            submatches: vec![SubMatch {
                m: Data::text("Sherlock Holmes"),
                replacement: None,
                start: 48,
                end: 63,
            },],
        }
    );
    assert_eq!(msgs[3].unwrap_end().path, Some(Data::text("sherlock")));
    assert_eq!(msgs[3].unwrap_end().binary_offset, None);
    assert_eq!(msgs[4].unwrap_summary().stats.searches_with_match, 1);
    assert_eq!(msgs[4].unwrap_summary().stats.bytes_printed, 494);
});

rgtest!(replacement, |dir: Dir, mut cmd: TestCommand| {
    dir.create("sherlock", SHERLOCK);
    cmd.arg("--json")
        .arg("-B1")
        .arg("Sherlock Holmes")
        .args(["-r", "John Watson"])
        .arg("sherlock");

    let msgs = json_decode(&cmd.stdout());

    assert_eq!(
        msgs[0].unwrap_begin(),
        Begin { path: Some(Data::text("sherlock")) }
    );
    assert_eq!(
        msgs[1].unwrap_context(),
        Context {
            path: Some(Data::text("sherlock")),
            lines: Data::text(
                "Holmeses, success in the province of \
                 detective work must always\n",
            ),
            line_number: Some(2),
            absolute_offset: 65,
            submatches: vec![],
        }
    );
    assert_eq!(
        msgs[2].unwrap_match(),
        Match {
            path: Some(Data::text("sherlock")),
            lines: Data::text(
                "be, to a very large extent, the result of luck. \
                 Sherlock Holmes\n",
            ),
            line_number: Some(3),
            absolute_offset: 129,
            submatches: vec![SubMatch {
                m: Data::text("Sherlock Holmes"),
                replacement: Some(Data::text("John Watson")),
                start: 48,
                end: 63,
            },],
        }
    );
    assert_eq!(msgs[3].unwrap_end().path, Some(Data::text("sherlock")));
    assert_eq!(msgs[3].unwrap_end().binary_offset, None);
    assert_eq!(msgs[4].unwrap_summary().stats.searches_with_match, 1);
    assert_eq!(msgs[4].unwrap_summary().stats.bytes_printed, 531);
});

rgtest!(quiet_stats, |dir: Dir, mut cmd: TestCommand| {
    dir.create("sherlock", SHERLOCK);
    cmd.arg("--json")
        .arg("--quiet")
        .arg("--stats")
        .arg("Sherlock Holmes")
        .arg("sherlock");

    let msgs = json_decode(&cmd.stdout());
    assert_eq!(msgs[0].unwrap_summary().stats.searches_with_match, 1);
    assert_eq!(msgs[0].unwrap_summary().stats.bytes_searched, 367);
});

#[cfg(unix)]
rgtest!(notutf8, |dir: Dir, mut cmd: TestCommand| {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    // This test does not work with PCRE2 because PCRE2 does not support the
    // `u` flag.
    if dir.is_pcre2() {
        return;
    }
    // macOS doesn't like this either... sigh.
    if cfg!(target_os = "macos") {
        return;
    }

    let name = &b"foo\xFFbar"[..];
    let contents = &b"quux\xFFbaz"[..];

    // APFS does not support creating files with invalid UTF-8 bytes, so just
    // skip the test if we can't create our file. Presumably we don't need this
    // check if we're already skipping it on macOS, but maybe other file
    // systems won't like this test either?
    if !dir.try_create_bytes(OsStr::from_bytes(name), contents).is_ok() {
        return;
    }
    cmd.arg("--json").arg(r"(?-u)\xFF");

    let msgs = json_decode(&cmd.stdout());

    assert_eq!(
        msgs[0].unwrap_begin(),
        Begin { path: Some(Data::bytes("Zm9v/2Jhcg==")) }
    );
    assert_eq!(
        msgs[1].unwrap_match(),
        Match {
            path: Some(Data::bytes("Zm9v/2Jhcg==")),
            lines: Data::bytes("cXV1eP9iYXo="),
            line_number: Some(1),
            absolute_offset: 0,
            submatches: vec![SubMatch {
                m: Data::bytes("/w=="),
                replacement: None,
                start: 4,
                end: 5,
            },],
        }
    );
});

rgtest!(notutf8_file, |dir: Dir, mut cmd: TestCommand| {
    use std::ffi::OsStr;

    // This test does not work with PCRE2 because PCRE2 does not support the
    // `u` flag.
    if dir.is_pcre2() {
        return;
    }

    let name = "foo";
    let contents = &b"quux\xFFbaz"[..];

    // APFS does not support creating files with invalid UTF-8 bytes, so just
    // skip the test if we can't create our file.
    if !dir.try_create_bytes(OsStr::new(name), contents).is_ok() {
        return;
    }
    cmd.arg("--json").arg(r"(?-u)\xFF");

    let msgs = json_decode(&cmd.stdout());

    assert_eq!(
        msgs[0].unwrap_begin(),
        Begin { path: Some(Data::text("foo")) }
    );
    assert_eq!(
        msgs[1].unwrap_match(),
        Match {
            path: Some(Data::text("foo")),
            lines: Data::bytes("cXV1eP9iYXo="),
            line_number: Some(1),
            absolute_offset: 0,
            submatches: vec![SubMatch {
                m: Data::bytes("/w=="),
                replacement: None,
                start: 4,
                end: 5,
            },],
        }
    );
});

// See: https://github.com/BurntSushi/ripgrep/issues/416
//
// This test in particular checks that our match does _not_ include the `\r`
// even though the '$' may be rewritten as '(?:\r??$)' and could thus include
// `\r` in the match.
rgtest!(crlf, |dir: Dir, mut cmd: TestCommand| {
    dir.create("sherlock", SHERLOCK_CRLF);
    cmd.arg("--json").arg("--crlf").arg(r"Sherlock$").arg("sherlock");

    let msgs = json_decode(&cmd.stdout());

    assert_eq!(
        msgs[1].unwrap_match().submatches[0].clone(),
        SubMatch {
            m: Data::text("Sherlock"),
            replacement: None,
            start: 56,
            end: 64
        },
    );
});

// See: https://github.com/BurntSushi/ripgrep/issues/1095
//
// This test checks that we don't drop the \r\n in a matching line when --crlf
// mode is enabled.
rgtest!(r1095_missing_crlf, |dir: Dir, mut cmd: TestCommand| {
    dir.create("foo", "test\r\n");

    // Check without --crlf flag.
    let msgs = json_decode(&cmd.arg("--json").arg("test").stdout());
    assert_eq!(msgs.len(), 4);
    assert_eq!(msgs[1].unwrap_match().lines, Data::text("test\r\n"));

    // Now check with --crlf flag.
    let msgs = json_decode(&cmd.arg("--crlf").stdout());
    assert_eq!(msgs.len(), 4);
    assert_eq!(msgs[1].unwrap_match().lines, Data::text("test\r\n"));
});

// See: https://github.com/BurntSushi/ripgrep/issues/1095
//
// This test checks that we don't return empty submatches when matching a `\n`
// in CRLF mode.
rgtest!(r1095_crlf_empty_match, |dir: Dir, mut cmd: TestCommand| {
    dir.create("foo", "test\r\n\n");

    // Check without --crlf flag.
    let msgs = json_decode(&cmd.arg("-U").arg("--json").arg("\n").stdout());
    assert_eq!(msgs.len(), 4);

    let m = msgs[1].unwrap_match();
    assert_eq!(m.lines, Data::text("test\r\n\n"));
    assert_eq!(m.submatches[0].m, Data::text("\n"));
    assert_eq!(m.submatches[1].m, Data::text("\n"));

    // Now check with --crlf flag.
    let msgs = json_decode(&cmd.arg("--crlf").stdout());
    assert_eq!(msgs.len(), 4);

    let m = msgs[1].unwrap_match();
    assert_eq!(m.lines, Data::text("test\r\n\n"));
    assert_eq!(m.submatches[0].m, Data::text("\n"));
    assert_eq!(m.submatches[1].m, Data::text("\n"));
});

// See: https://github.com/BurntSushi/ripgrep/issues/1412
rgtest!(r1412_look_behind_match_missing, |dir: Dir, mut cmd: TestCommand| {
    // Only PCRE2 supports look-around.
    if !dir.is_pcre2() {
        return;
    }

    dir.create("test", "foo\nbar\n");

    let msgs = json_decode(
        &cmd.arg("-U").arg("--json").arg(r"(?<=foo\n)bar").stdout(),
    );
    assert_eq!(msgs.len(), 4);

    let m = msgs[1].unwrap_match();
    assert_eq!(m.lines, Data::text("bar\n"));
    assert_eq!(m.submatches.len(), 1);
});

/// 主组合测试：验证 --json --hidden -g '*.rs' 'TODO|FIXME' 的核心路径
/// 使用 --sort path 确保文件顺序稳定：.hidden/mod.rs < src/lib.rs (按字典序)
/// 预期事件流：[文件1 Begin, Match, Match, End, 文件2 Begin, Match, Match, End, Summary]
/// 总计：9 条消息
rgtest!(
    json_hidden_glob_todo_fixme_combined,
    |dir: Dir, mut cmd: TestCommand| {
        dir.create_dir("src");
        dir.create_dir(".hidden");

        dir.create("src/lib.rs", "// TODO: feature\n// FIXME: bug\n");
        dir.create(".hidden/mod.rs", "// TODO: hidden todo\n// FIXME: hidden fix\n");

        // --sort path 确保文件按路径字典序输出，事件顺序稳定可预测
        // 顺序：.hidden/mod.rs (以 '.' 开头) < src/lib.rs
        cmd.arg("-n")
            .arg("--json")
            .arg("--hidden")
            .arg("-g")
            .arg("*.rs")
            .arg("TODO|FIXME")
            .arg("--sort")
            .arg("path");

        let msgs = json_decode(&cmd.stdout());

        // 验证消息总数：每个文件 4 条(Begin+2Match+End) * 2文件 + 1条Summary = 9
        assert_eq!(msgs.len(), 9, "expected 9 messages, got {}", msgs.len());

        // ========== 文件1: .hidden/mod.rs ==========
        // Begin 事件
        let m0 = msgs[0].unwrap_begin();
        assert_eq!(m0.path, Some(Data::text(".hidden/mod.rs")));

        // Match 1: TODO (第1行)
        let m1 = msgs[1].unwrap_match();
        assert_eq!(m1.path, Some(Data::text(".hidden/mod.rs")));
        assert_eq!(m1.line_number, Some(1));
        assert_eq!(m1.lines, Data::text("// TODO: hidden todo\n"));
        assert_eq!(m1.submatches[0].m, Data::text("TODO"));

        // Match 2: FIXME (第2行)
        let m2 = msgs[2].unwrap_match();
        assert_eq!(m2.path, Some(Data::text(".hidden/mod.rs")));
        assert_eq!(m2.line_number, Some(2));
        assert_eq!(m2.lines, Data::text("// FIXME: hidden fix\n"));
        assert_eq!(m2.submatches[0].m, Data::text("FIXME"));

        // End 事件
        let m3 = msgs[3].unwrap_end();
        assert_eq!(m3.path, Some(Data::text(".hidden/mod.rs")));

        // ========== 文件2: src/lib.rs ==========
        // Begin 事件
        let m4 = msgs[4].unwrap_begin();
        assert_eq!(m4.path, Some(Data::text("src/lib.rs")));

        // Match 1: TODO (第1行)
        let m5 = msgs[5].unwrap_match();
        assert_eq!(m5.path, Some(Data::text("src/lib.rs")));
        assert_eq!(m5.line_number, Some(1));
        assert_eq!(m5.lines, Data::text("// TODO: feature\n"));
        assert_eq!(m5.submatches[0].m, Data::text("TODO"));

        // Match 2: FIXME (第2行)
        let m6 = msgs[6].unwrap_match();
        assert_eq!(m6.path, Some(Data::text("src/lib.rs")));
        assert_eq!(m6.line_number, Some(2));
        assert_eq!(m6.lines, Data::text("// FIXME: bug\n"));
        assert_eq!(m6.submatches[0].m, Data::text("FIXME"));

        // End 事件
        let m7 = msgs[7].unwrap_end();
        assert_eq!(m7.path, Some(Data::text("src/lib.rs")));

        // ========== Summary ==========
        let m8 = msgs[8].unwrap_summary();
        assert_eq!(m8.stats.searches, 2);
        assert_eq!(m8.stats.searches_with_match, 2);
        assert_eq!(m8.stats.matched_lines, 4);
        assert_eq!(m8.stats.matches, 4);
    }
);

/// 对照测试1：验证 --hidden 包含隐藏文件
/// 断言：无 --hidden 时隐藏.rs文件被跳过；有 --hidden 时被包含
rgtest!(
    json_hidden_flag_effect,
    |dir: Dir, mut cmd: TestCommand| {
        dir.create_dir(".hidden");
        dir.create("lib.rs", "// TODO: normal\n");
        dir.create(".hidden/mod.rs", "// TODO: hidden\n");

        // 无 --hidden：只有 lib.rs 被搜索
        let msgs_no_hidden = json_decode(
            &cmd.arg("--json").arg("-g").arg("*.rs").arg("TODO").stdout()
        );
        let count_no_hidden = msgs_no_hidden
            .iter()
            .filter(|m| matches!(m, Message::Match(_)))
            .count();
        assert_eq!(count_no_hidden, 1, "without --hidden, should match only lib.rs");

        // 有 --hidden：两个文件都被搜索
        let msgs_with_hidden = json_decode(
            &dir.command()
                .arg("--json")
                .arg("--hidden")
                .arg("-g")
                .arg("*.rs")
                .arg("TODO")
                .stdout()
        );
        let count_with_hidden = msgs_with_hidden
            .iter()
            .filter(|m| matches!(m, Message::Match(_)))
            .count();
        assert_eq!(count_with_hidden, 2, "with --hidden, should match both files");

        // 验证隐藏文件确实出现在输出中
        let hidden_path_found = msgs_with_hidden.iter().any(|m| {
            match m {
                Message::Begin(b) => b.path == Some(Data::text(".hidden/mod.rs")),
                Message::Match(m) => m.path == Some(Data::text(".hidden/mod.rs")),
                Message::End(e) => e.path == Some(Data::text(".hidden/mod.rs")),
                _ => false,
            }
        });
        assert!(hidden_path_found, "hidden file path should appear in JSON output");
    }
);

/// 对照测试2：验证 -g '*.rs' 过滤非 Rust 文件
/// 断言：有 -g '*.rs' 时非.rs文件被排除；无 -g 时被包含
rgtest!(
    json_glob_filter_effect,
    |dir: Dir, mut cmd: TestCommand| {
        dir.create("lib.rs", "// TODO: rust\n");
        dir.create("note.txt", "TODO: text\n");
        dir.create("main.py", "# TODO: python\n");

        // 有 -g '*.rs'：只有 lib.rs 被搜索
        let msgs_with_glob = json_decode(
            &cmd.arg("--json").arg("--hidden").arg("-g").arg("*.rs").arg("TODO").stdout()
        );
        let count_with_glob = msgs_with_glob
            .iter()
            .filter(|m| matches!(m, Message::Match(_)))
            .count();
        assert_eq!(count_with_glob, 1, "with -g '*.rs', should match only .rs files");

        // 验证 .rs 文件的路径
        let rs_match = msgs_with_glob.iter().find(|m| matches!(m, Message::Match(_)));
        assert!(rs_match.is_some());
        assert_eq!(
            rs_match.unwrap().unwrap_match().path,
            Some(Data::text("lib.rs"))
        );

        // 无 -g：三个文件都被搜索
        let msgs_no_glob = json_decode(
            &dir.command()
                .arg("--json")
                .arg("--hidden")
                .arg("TODO")
                .stdout()
        );
        let count_no_glob = msgs_no_glob
            .iter()
            .filter(|m| matches!(m, Message::Match(_)))
            .count();
        assert_eq!(count_no_glob, 3, "without -g, should match all file types");

        // 验证非 .rs 文件被包含
        let txt_found = msgs_no_glob.iter().any(|m| {
            matches!(m, Message::Match(x) if x.path == Some(Data::text("note.txt")))
        });
        let py_found = msgs_no_glob.iter().any(|m| {
            matches!(m, Message::Match(x) if x.path == Some(Data::text("main.py")))
        });
        assert!(txt_found, "note.txt should be matched without -g filter");
        assert!(py_found, "main.py should be matched without -g filter");
    }
);
