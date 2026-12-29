// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

package com.tcllsp.jetbrains.testing

import com.google.gson.JsonParser
import kotlin.test.Test
import kotlin.test.assertContains
import kotlin.test.assertEquals
import kotlin.test.assertNull

class TestProtocolTest {
    private val converter = RunnerEventConverter()

    private fun messages(json: String): List<String> =
        converter.convert(json).orEmpty().map { (it as RunnerOutput.Message).text }

    @Test
    fun `a run becomes a suite with one entry for each test`() {
        val file = messages("""{"event":"file","file":"/w/a.test"}""").single()
        assertContains(file, "testSuiteStarted name='a.test'")
        assertContains(file, "locationHint='tcltest:///w/a.test#1'")

        val passed = messages(
            """{"event":"test","file":"/w/a.test","line":12,"name":"a-1","status":"passed","durationMs":3}""",
        )
        assertEquals(2, passed.size)
        assertContains(passed[0], "testStarted name='a-1' locationHint='tcltest:///w/a.test#12'")
        assertContains(passed[1], "testFinished name='a-1' duration='3'")

        val end = messages("""{"event":"fileEnd","file":"/w/a.test","passed":1,"failed":0,"skipped":0}""")
        assertContains(end.single(), "testSuiteFinished name='a.test'")
    }

    @Test
    fun `a failure keeps every message and compares the first pair of values`() {
        val failed = messages(
            """{"event":"test","name":"a-2","status":"failed","failures":[""" +
                """{"kind":"cleanup","message":"cleanup failed","errorInfo":"trace"},""" +
                """{"kind":"result","message":"wrong result","expected":"[1]","actual":"2"}]}""",
        )[1]
        assertContains(failed, "message='cleanup failed|nwrong result'")
        assertContains(failed, "details='trace'")
        assertContains(failed, "expected='|[1|]' actual='2'")
    }

    @Test
    fun `output during a test starts it once`() {
        val output = messages("""{"event":"output","test":"a-3","stream":"stderr","text":"oops"}""")
        assertContains(output[0], "testStarted name='a-3'")
        assertContains(output[1], "testStdErr name='a-3' out='oops|n'")
        val result = messages("""{"event":"test","name":"a-3","status":"passed"}""")
        assertContains(result.single(), "testFinished")
    }

    @Test
    fun `a file that stopped is a failure`() {
        messages("""{"event":"file","file":"C:\\w\\b.test"}""")
        val end = messages("""{"event":"fileEnd","file":"C:\\w\\b.test","passed":0,"failed":0,"skipped":0,"error":"boom"}""")
        assertContains(end[1], "testFailed name='The file stopped' message='boom'")
        assertContains(end.last(), "testSuiteFinished name='b.test'")
    }

    @Test
    fun `tests that need another shell are counted at the end`() {
        repeat(2) {
            val skipped = messages(
                """{"event":"test","name":"o-$it","status":"skipped","constraints":"testobj","needsShell":"tcltest"}""",
            )
            assertContains(skipped[1], "testIgnored name='o-$it' message='Skipped: testobj'")
        }
        val end = converter.convert("""{"event":"end","passed":0,"failed":0,"skipped":2}""")
        val text = (end?.single() as RunnerOutput.Text).text
        assertEquals("2 tests need the tcltest shell. Select it in the run configuration.\n", text)
    }

    @Test
    fun `other text and unknown events are not lost or misread`() {
        assertNull(converter.convert("plain text"))
        assertNull(converter.convert("{\"a\":1}"))
        assertNull(converter.convert("12"))
        assertEquals(emptyList(), converter.convert("""{"event":"later"}"""))
        val version = converter.convert("""{"event":"start","version":2}""")?.single() as RunnerOutput.Text
        assertEquals(true, version.isError)
    }

    @Test
    fun `arguments name the shell or its path, the tests, then tcltest's own options`() {
        val common = listOf("--tcltest", "--json", "--stop-on-eof", "--cwd", "/w")
        assertEquals(
            common + listOf("--shell", "tcltest", "--name", "a b", "/w/a.test", "--", "-verbose", "p"),
            runnerArguments("/w/a.test", "/w", listOf("a b"), "tcltest", "", listOf("-verbose", "p")),
        )
        assertEquals(
            common + listOf("--tclsh", "/opt/tclsh9.0", "/w/a.test"),
            runnerArguments("/w/a.test", "/w", List(4000) { "long-$it" }, "tclsh", " /opt/tclsh9.0 ", emptyList()),
        )
    }

    @Test
    fun `test names survive the field of the run configuration`() {
        val names = listOf("a-1.1", "a b", "{x} y", "z")
        assertEquals("a-1.1 {a b} {{x} y} z", joinTestNames(names))
        assertEquals(names, splitTestNames(joinTestNames(names)))
        assertEquals(emptyList(), splitTestNames("  "))
        assertEquals(listOf("open"), splitTestNames("{open"))
    }

    @Test
    fun `locations and listed tests are read back`() {
        assertEquals("/w/a#b.test" to 12, parseLocation(location("/w/a#b.test", 12).substringAfter("://")))
        val answer = """[{"name":"a-1","description":null,
            "range":{"start":{"line":3,"character":0},"end":{"line":5,"character":1}},
            "selectionRange":{"start":{"line":3,"character":5},"end":{"line":3,"character":8}}}]"""
        val expected = listOf(ListedTest("a-1", 3, 5))
        assertEquals(expected, parseListedTests(JsonParser.parseString(answer)))
        assertEquals(emptyList(), parseListedTests(null))
    }
}
