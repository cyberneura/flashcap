// builtLine / versionLine (src/lib/built.ts): the two About lines. Dates are made from local values
// (`new Date(2026, 11, 3, 10, 20)`). CI runs in UTC, so making them from Unix seconds would make the
// expected values change with the machine's time zone
import assert from "node:assert/strict";
import { builtLine, versionLine, zoneName } from "../src/lib/built.ts";

// The first line is "Version " + the version. No v prefix
assert.equal(versionLine("0.25.0"), "Version 0.25.0");

// The local date and time down to the minute, in parentheses together with the abbreviation (no seconds)
assert.equal(builtLine(new Date(2026, 11, 3, 10, 20, 59), "JST"), "(2026-12-03 10:20 JST)");

// Month, day, hour and minute are zero-padded
assert.equal(builtLine(new Date(2026, 0, 5, 7, 3), "PDT"), "(2026-01-05 07:03 PDT)");

// 24-hour clock
assert.equal(builtLine(new Date(2026, 11, 3, 23, 59), "JST"), "(2026-12-03 23:59 JST)");

// A numeric abbreviation for a region without a letter abbreviation is shown as is
assert.equal(builtLine(new Date(2026, 11, 3, 0, 0), "+04"), "(2026-12-03 00:00 +04)");

// When the OS has no abbreviation (Windows), fall back to the WebView's name
assert.equal(builtLine(new Date(2026, 11, 3, 23, 59), null, () => "GMT+9"), "(2026-12-03 23:59 GMT+9)");
assert.equal(builtLine(new Date(2026, 11, 3, 23, 59), "", () => "GMT+9"), "(2026-12-03 23:59 GMT+9)");

// If no name is available from anywhere, omit the abbreviation without leaving a trailing space
assert.equal(builtLine(new Date(2026, 11, 3, 10, 20), null, () => ""), "(2026-12-03 10:20)");

// The WebView (here Node) names the time zone. Which name depends on the machine and the language
assert.notEqual(zoneName(new Date(2026, 11, 3, 10, 20)), "");

console.log("built tests passed");
