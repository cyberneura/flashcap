// builtLine / versionLine (src/lib/built.ts): About の 2 行。日時はローカルの値
// (`new Date(2026, 11, 3, 10, 20)`) で作る。CI は UTC で動くので、Unix 秒から作ると
// 期待値がマシンのタイムゾーンで変わる
import assert from "node:assert/strict";
import { builtLine, versionLine, zoneName } from "../src/lib/built.ts";

// 1 行目は "Version " + バージョン。v は付けない
assert.equal(versionLine("0.25.0"), "Version 0.25.0");

// ローカルの年月日・時分を分まで、略称と一緒に丸括弧で囲む (秒は出さない)
assert.equal(builtLine(new Date(2026, 11, 3, 10, 20, 59), "JST"), "(2026-12-03 10:20 JST)");

// 月・日・時・分をゼロ埋めする
assert.equal(builtLine(new Date(2026, 0, 5, 7, 3), "PDT"), "(2026-01-05 07:03 PDT)");

// 24 時間表記
assert.equal(builtLine(new Date(2026, 11, 3, 23, 59), "JST"), "(2026-12-03 23:59 JST)");

// 文字の略称が無い地域の数字の略称はそのまま出す
assert.equal(builtLine(new Date(2026, 11, 3, 0, 0), "+04"), "(2026-12-03 00:00 +04)");

// OS が略称を持たない時 (Windows) は WebView の名前で補う
assert.equal(builtLine(new Date(2026, 11, 3, 23, 59), null, () => "GMT+9"), "(2026-12-03 23:59 GMT+9)");
assert.equal(builtLine(new Date(2026, 11, 3, 23, 59), "", () => "GMT+9"), "(2026-12-03 23:59 GMT+9)");

// どこからも名前が取れなければ、末尾に空白を残さず略称を省く
assert.equal(builtLine(new Date(2026, 11, 3, 10, 20), null, () => ""), "(2026-12-03 10:20)");

// WebView (ここでは Node) がタイムゾーンに名前を付ける。どの名前かはマシンと言語による
assert.notEqual(zoneName(new Date(2026, 11, 3, 10, 20)), "");

console.log("built tests passed");
