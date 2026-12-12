# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

require "json"
require_relative "../ruby/lib/bigip"

client = BigIP::Client.new
ARGV.each do |path|
  request = JSON.parse(File.read(path, encoding: "UTF-8"))
  begin
    result = client.invoke(request.fetch("operation"), request.fetch("input"))
    puts JSON.generate(version: 1, result: result)
  rescue BigIP::BindingError => error
    puts JSON.generate(version: 1, error: { code: error.code, message: error.message })
  end
end
