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

import com.google.gson.JsonObject
import com.google.gson.JsonParser
import com.google.gson.JsonSyntaxException
import com.intellij.execution.testframework.sm.ServiceMessageBuilder

internal const val TEST_LOCATION_PROTOCOL = "tcltest"
private const val PROTOCOL_VERSION = 1

/** Windows refuses a command line of more than 32,767 characters. */
private const val MAX_NAMES_LENGTH = 16_000

/** The arguments of `tcl-lsp-server` that run one test file. */
internal fun runnerArguments(
    file: String,
    workingDirectory: String,
    names: List<String>,
    shell: String,
    shellPath: String,
    tcltestOptions: List<String>,
): List<String> = buildList {
    addAll(listOf("--tcltest", "--json", "--stop-on-eof", "--cwd", workingDirectory))
    addAll(if (shellPath.isBlank()) listOf("--shell", shell) else listOf("--tclsh", shellPath.trim()))
    // A longer list runs the whole file, which has every wanted test too.
    if (names.sumOf { it.length + 10 } <= MAX_NAMES_LENGTH) {
        names.forEach { addAll(listOf("--name", it)) }
    }
    add(file)
    if (tcltestOptions.isNotEmpty()) {
        add("--")
        addAll(tcltestOptions)
    }
}

/** What the test tree does with one line of the runner. */
internal sealed interface RunnerOutput {
    /** A TeamCity service message, which the IDE's test tree reads. */
    data class Message(val text: String) : RunnerOutput

    /** Text for the console. */
    data class Text(val text: String, val isError: Boolean = false) : RunnerOutput
}

/** Turns the JSON lines of `tcl test --json` into the messages of the test tree. */
internal class RunnerEventConverter {
    private var suite: String? = null
    private var file: String? = null
    private var startedTest: String? = null
    private val neededShells = linkedMapOf<String, Int>()

    /** The outputs for a line, or null for text that is not an event. */
    fun convert(line: String): List<RunnerOutput>? {
        val event = try {
            JsonParser.parseString(line) as? JsonObject
        } catch (_: JsonSyntaxException) {
            null
        } ?: return null
        return when (event.string("event")) {
            "start" -> start(event)
            "file" -> file(event)
            "test" -> test(event)
            "output" -> output(event)
            "fileEnd" -> fileEnd(event)
            "end" -> end()
            null -> null
            else -> emptyList()
        }
    }

    private fun start(event: JsonObject): List<RunnerOutput> {
        val version = event.get("version")?.asInt
        if (version != PROTOCOL_VERSION) {
            val text = "The test runner answers in version $version, which this plugin does not know.\n"
            return listOf(RunnerOutput.Text(text, isError = true))
        }
        val shell = "${event.string("shell") ?: "tclsh"} ${event.string("tclsh").orEmpty()}"
        val versions = "Tcl ${event.string("tcl") ?: "?"}, tcltest ${event.string("tcltest") ?: "?"}"
        return listOf(RunnerOutput.Text("$shell, $versions\n"))
    }

    private fun file(event: JsonObject): List<RunnerOutput> {
        val path = event.string("file").orEmpty()
        val name = path.substringAfterLast('/').substringAfterLast('\\')
        file = path
        suite = name
        return listOf(
            message(ServiceMessageBuilder.testSuiteStarted(name).addAttribute("locationHint", location(path, 1))),
        )
    }

    private fun test(event: JsonObject): List<RunnerOutput> = buildList {
        val name = event.string("name").orEmpty()
        val line = event.get("line")?.asInt
        val duration = event.get("durationMs")?.asLong
        addAll(startTest(name, line?.let { location(event.string("file") ?: file.orEmpty(), it) }))
        when (event.string("status")) {
            "failed" -> add(failure(name, event))
            "skipped" -> {
                val reason = event.string("constraints")
                val ignored = ServiceMessageBuilder.testIgnored(name)
                add(message(ignored.addAttribute("message", reason?.let { "Skipped: $it" } ?: "Skipped")))
                event.string("needsShell")?.let { neededShells.merge(it, 1, Int::plus) }
            }
        }
        val finished = ServiceMessageBuilder.testFinished(name)
        add(message(duration?.let { finished.addAttribute("duration", it.toString()) } ?: finished))
        startedTest = null
    }

    private fun startTest(name: String, location: String?): List<RunnerOutput> {
        if (startedTest == name) {
            return emptyList()
        }
        startedTest = name
        val started = ServiceMessageBuilder.testStarted(name)
        return listOf(message(location?.let { started.addAttribute("locationHint", it) } ?: started))
    }

    /** The tree holds one failure for each test, so the others go into its details. */
    private fun failure(name: String, event: JsonObject): RunnerOutput {
        val failures = event.getAsJsonArray("failures")?.map { it.asJsonObject }.orEmpty()
        val compared = failures.firstOrNull { it.string("expected") != null && it.string("actual") != null }
        val text = failures.mapNotNull { it.string("message") }.ifEmpty { listOf("The test failed.") }
        val failed = ServiceMessageBuilder.testFailed(name)
            .addAttribute("message", text.joinToString("\n"))
            .addAttribute("details", failures.mapNotNull { it.string("errorInfo") }.joinToString("\n"))
        if (compared != null) {
            failed.addAttribute("type", "comparisonFailure")
                .addAttribute("expected", compared.string("expected").orEmpty())
                .addAttribute("actual", compared.string("actual").orEmpty())
        }
        return message(failed)
    }

    private fun output(event: JsonObject): List<RunnerOutput> {
        val text = event.string("text").orEmpty().let { if (it.endsWith("\n")) it else "$it\n" }
        val isError = event.string("stream") == "stderr"
        val test = event.string("test") ?: return listOf(RunnerOutput.Text(text, isError))
        val builder = if (isError) ServiceMessageBuilder.testStdErr(test) else ServiceMessageBuilder.testStdOut(test)
        return startTest(test, null) + message(builder.addAttribute("out", text))
    }

    private fun fileEnd(event: JsonObject): List<RunnerOutput> = buildList {
        startedTest?.let { add(message(ServiceMessageBuilder.testFinished(it))) }
        startedTest = null
        event.string("error")?.let { error ->
            // Without a failed entry the tree would show a file that died as passed.
            val name = "The file stopped"
            add(message(ServiceMessageBuilder.testStarted(name).addAttribute("locationHint", location(file.orEmpty(), 1))))
            add(message(ServiceMessageBuilder.testFailed(name).addAttribute("message", error)))
            add(message(ServiceMessageBuilder.testFinished(name)))
        }
        suite?.let { add(message(ServiceMessageBuilder.testSuiteFinished(it))) }
        suite = null
    }

    private fun end(): List<RunnerOutput> = neededShells.map { (shell, count) ->
        val tests = if (count == 1) "1 test needs" else "$count tests need"
        RunnerOutput.Text("$tests the $shell shell. Select it in the run configuration.\n")
    }

    private fun message(builder: ServiceMessageBuilder) = RunnerOutput.Message(builder.toString())
}

private fun JsonObject.string(key: String): String? = get(key)?.takeIf { it.isJsonPrimitive }?.asString

internal fun location(path: String, line: Int) = "$TEST_LOCATION_PROTOCOL://$path#$line"

/** The path and the line, from 1, of a [location] without its protocol. */
internal fun parseLocation(path: String): Pair<String, Int> =
    path.substringBeforeLast('#') to (path.substringAfterLast('#', "1").toIntOrNull() ?: 1)
