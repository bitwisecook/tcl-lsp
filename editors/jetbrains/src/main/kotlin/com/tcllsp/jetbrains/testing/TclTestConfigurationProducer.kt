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

import com.intellij.execution.actions.ConfigurationContext
import com.intellij.execution.actions.LazyRunConfigurationProducer
import com.intellij.execution.configurations.ConfigurationFactory
import com.intellij.execution.configurations.ConfigurationTypeUtil
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.components.service
import com.intellij.openapi.util.Ref
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.psi.PsiElement
import com.tcllsp.jetbrains.TclFileType

/** Offers "Run" in the menus of a test file, for the test at the caret or the whole file. */
class TclTestConfigurationProducer : LazyRunConfigurationProducer<TclTestConfiguration>() {
    override fun getConfigurationFactory(): ConfigurationFactory =
        ConfigurationTypeUtil.findConfigurationType(TclTestConfigurationType::class.java).factory

    override fun setupConfigurationFromContext(
        configuration: TclTestConfiguration,
        context: ConfigurationContext,
        sourceElement: Ref<PsiElement>,
    ): Boolean {
        val (file, names) = selection(context) ?: return false
        configuration.select(file, names)
        return true
    }

    override fun isConfigurationFromContext(
        configuration: TclTestConfiguration,
        context: ConfigurationContext,
    ): Boolean {
        val (file, names) = selection(context) ?: return false
        return configuration.runs(file, names)
    }

    private fun selection(context: ConfigurationContext): Pair<VirtualFile, List<String>>? {
        val file = context.location?.virtualFile ?: return null
        if (!file.isInLocalFileSystem || file.fileType !is TclFileType) {
            return null
        }
        val editor = CommonDataKeys.EDITOR.getData(context.dataContext)
        val test = editor?.let {
            context.project.service<TclTestGutter>().testAt(it.document, it.caretModel.logicalPosition.line)
        }
        return when {
            test != null -> file to listOf(test.name)
            file.extension.equals("test", ignoreCase = true) -> file to emptyList()
            else -> null
        }
    }
}
