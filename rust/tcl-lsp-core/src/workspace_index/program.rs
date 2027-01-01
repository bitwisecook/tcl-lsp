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

//! Which files run in one interpreter with a given file (#3628).
//!
//! A workspace holds many programs. Two files belong to one when a third (or
//! one of the two) loads both, through `source` or `package require`:
//!
//! ```tcl
//! # app.tcl
//! source [file join $dir util.tcl]   ;# app.tcl and util.tcl: one program
//! package require store              ;# …and the files providing `store`
//! # other.tcl
//! source [file join $dir util.tcl]   ;# never runs with app.tcl
//! ```

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use tcl_lexer::Span;

use super::{WorkspaceIndex, is_literal_name};

/// The package the interpreter itself provides, so no file loads it.
const INTERPRETER_PACKAGE: &str = "Tcl";

/// One statement that loads other files.
#[derive(Debug, Clone)]
struct Load {
    at: u32,
    enclosing_body: Option<Span>,
    /// Document slots of the loaded files.
    children: Vec<usize>,
}

/// Every load statement of the index, by document slot.
#[derive(Debug, Default)]
pub(super) struct LoadGraph {
    loads: Vec<Vec<Load>>,
    parents: Vec<Vec<usize>>,
    /// Documents with a load statement that names no indexed file.
    unplaced: HashSet<usize>,
}

impl LoadGraph {
    fn build(index: &WorkspaceIndex) -> Self {
        let mut graph = Self {
            loads: vec![Vec::new(); index.docs.len()],
            parents: vec![Vec::new(); index.docs.len()],
            unplaced: HashSet::new(),
        };
        graph.add_sources(index);
        graph.add_packages(index);
        for loads in &mut graph.loads {
            loads.sort_by_key(|load| load.at);
        }
        for (parent, loads) in graph.loads.iter().enumerate() {
            for &child in loads.iter().flat_map(|load| &load.children) {
                graph.parents[child].push(parent);
            }
        }
        graph
    }

    fn add_sources(&mut self, index: &WorkspaceIndex) {
        let resolved: HashMap<(&str, Span), String> = index
            .resolved_sources()
            .map(|(source, child)| ((source.uri.as_str(), source.range), child))
            .collect();
        let mut by_file_name: Option<HashMap<String, Vec<usize>>> = None;
        for source in index.sources() {
            let Some(&parent) = index.slots.get(&source.uri) else {
                continue;
            };
            let child = resolved.get(&(source.uri.as_str(), source.range));
            let children = match child {
                Some(child) => index.slots.get(child).copied().into_iter().collect(),
                None => written_file_name(&source.raw_path)
                    .and_then(|name| {
                        by_file_name
                            .get_or_insert_with(|| slots_by_file_name(index))
                            .get(name)
                            .cloned()
                    })
                    .unwrap_or_default(),
            };
            self.add(
                parent,
                source.range.start(),
                source.enclosing_body,
                children,
            );
        }
    }

    fn add_packages(&mut self, index: &WorkspaceIndex) {
        let mut providers: HashMap<&str, Vec<usize>> = HashMap::new();
        let provided = index.package_provides().map(|p| (&p.name, &p.uri));
        let registered = index.package_ifneededs().map(|p| (&p.name, &p.uri));
        for (name, uri) in provided.chain(registered) {
            if let Some(&slot) = index.slots.get(uri) {
                let slots = providers.entry(name).or_default();
                if !slots.contains(&slot) {
                    slots.push(slot);
                }
            }
        }
        for require in index.package_requires() {
            let Some(&parent) = index.slots.get(&require.uri) else {
                continue;
            };
            if require.name == INTERPRETER_PACKAGE {
                continue;
            }
            let children = is_literal_name(&require.name)
                .then(|| providers.get(require.name.as_str()).cloned())
                .flatten()
                .unwrap_or_default();
            self.add(parent, require.at, require.enclosing_body, children);
        }
    }

    fn add(&mut self, parent: usize, at: u32, enclosing_body: Option<Span>, children: Vec<usize>) {
        if children.is_empty() {
            self.unplaced.insert(parent);
            return;
        }
        self.loads[parent].push(Load {
            at,
            enclosing_body,
            children,
        });
    }

    fn children(&self, slot: usize) -> impl Iterator<Item = usize> + '_ {
        self.loads[slot]
            .iter()
            .flat_map(|load| load.children.iter().copied())
    }

    fn program_of(&self, slot: usize) -> Program {
        let loaders = closure([slot], |s| self.parents[s].iter().copied());
        let members = closure(loaders, |s| self.children(s));
        let loads_unplaced = closure([slot], |s| self.children(s)).any_in(&self.unplaced);
        Program {
            members: members.0,
            loads_unplaced,
        }
    }
}

/// A set of document slots closed under a step.
struct Closure(HashSet<usize>);

impl Closure {
    fn any_in(&self, slots: &HashSet<usize>) -> bool {
        self.0.iter().any(|slot| slots.contains(slot))
    }
}

impl IntoIterator for Closure {
    type Item = usize;
    type IntoIter = std::collections::hash_set::IntoIter<usize>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

fn closure<I: Iterator<Item = usize>>(
    from: impl IntoIterator<Item = usize>,
    step: impl Fn(usize) -> I,
) -> Closure {
    let mut seen: HashSet<usize> = from.into_iter().collect();
    let mut queue: Vec<usize> = seen.iter().copied().collect();
    while let Some(slot) = queue.pop() {
        queue.extend(step(slot).filter(|&next| seen.insert(next)));
    }
    Closure(seen)
}

/// The literal file name a computed `source` path ends in: `util.tcl` in
/// `$dir/util.tcl` and in `[file join $dir util.tcl]`.
fn written_file_name(raw_path: &str) -> Option<&str> {
    let name = raw_path
        .trim_end_matches([']', '"', '}', ' '])
        .rsplit(['/', ' ', '\t', '"', '{', '['])
        .next()?;
    (!name.is_empty() && !name.contains(['$', ']', '}', '(', ')', '\\'])).then_some(name)
}

fn slots_by_file_name(index: &WorkspaceIndex) -> HashMap<String, Vec<usize>> {
    let mut names: HashMap<String, Vec<usize>> = HashMap::new();
    for (uri, &slot) in &index.slots {
        let path = index.source_entry_path.and_then(|path| path(uri));
        let path = path.as_deref().unwrap_or(uri);
        if let Some(name) = path.rsplit(['/', '\\']).next() {
            names.entry(name.to_owned()).or_default().push(slot);
        }
    }
    for slots in names.values_mut() {
        slots.sort_unstable();
    }
    names
}

/// The files that can run in one interpreter with a given file, itself
/// included. Built by [`WorkspaceIndex::program_of`].
#[derive(Debug)]
pub struct Program {
    members: HashSet<usize>,
    loads_unplaced: bool,
}

impl Program {
    /// Whether the file, or one it loads, loads something the index can't
    /// name: `source [lindex $argv 0]`, or a package no indexed file has.
    #[must_use]
    pub fn loads_unplaced(&self) -> bool {
        self.loads_unplaced
    }

    /// Whether a file outside the program may still be the one that defines
    /// the file's commands. Only a file that loads nothing, and that nothing
    /// loads, says nothing about its program (#1331).
    pub(super) fn is_unstated(&self) -> bool {
        self.members.len() == 1 && !self.loads_unplaced
    }
}

/// The packs and documents that were asked for, and what they import.
type KeptImports = (
    u64,
    Vec<(String, String)>,
    Arc<HashMap<String, Vec<(String, String)>>>,
);
pub(super) type ImportAnswer = Mutex<Option<KeptImports>>;

/// What runs when a file does.
#[derive(Default)]
struct Run {
    /// The files it loads, in the order they start.
    order: Vec<usize>,
    /// The procedure bodies that are called.
    called: HashSet<(usize, Span)>,
}

/// A `namespace import` into the global namespace.
struct GlobalImport<'a> {
    source: &'a str,
    pattern: &'a str,
    /// The definition body it is in, if any.
    body: Option<Span>,
}

impl super::DocumentRecords {
    fn global_imports(&self) -> impl Iterator<Item = GlobalImport<'_>> {
        let globs = (self.glob_imports.iter())
            .filter(|import| import.ns == "::")
            .map(|import| {
                (
                    &import.source_ns,
                    &import.tail_pattern,
                    import.enclosing_body,
                )
            });
        let exact = (self.command_links.iter())
            .filter_map(|link| Some((&link.linked_qname, link.import_gate.as_ref()?)))
            .filter(|(linked, _)| linked.rfind("::") == Some(0))
            .map(|(_, gate)| (&gate.source_ns, &gate.name, gate.enclosing_body));
        globs
            .chain(exact)
            .map(|(source, pattern, body)| GlobalImport {
                source,
                pattern,
                body,
            })
    }
}

#[derive(Clone, Copy)]
enum Event<'a> {
    Load(usize),
    /// The names that the call can mean.
    Call(&'a [String]),
}

/// What a file does that matters to [`Programs::run`].
struct Scripts<'a> {
    /// The events of its load level (`None`) and of its procedure bodies, in
    /// the order they run.
    events: HashMap<Option<Span>, Vec<Event<'a>>>,
    /// The procedures whose bodies load or call something. A later definition
    /// of a name replaces the earlier one.
    procs: Vec<(&'a str, Span)>,
}

/// What runs in the programs of one index. It reads each file only once,
/// however many programs load it.
pub struct Programs<'a> {
    index: &'a WorkspaceIndex,
    registry: &'a tcl_registry::CommandRegistry,
    graph: Arc<LoadGraph>,
    /// The files with a `package ifneeded`.
    registrars: HashSet<usize>,
    scripts: RefCell<HashMap<usize, Rc<Scripts<'a>>>>,
    runs: RefCell<HashMap<usize, Rc<Run>>>,
    importable: RefCell<HashMap<(&'a str, &'a str), Rc<Imported<'a>>>>,
}

/// Commands of the registry by the bare name an import gives them.
type Imported<'a> = BTreeMap<&'a str, &'a str>;

impl WorkspaceIndex {
    fn load_graph(&self) -> Arc<LoadGraph> {
        self.load_graph.get_or_build(|| LoadGraph::build(self))
    }

    /// The program `uri` belongs to, or `None` when it isn't indexed.
    #[must_use]
    pub fn program_of(&self, uri: &str) -> Option<Program> {
        let &slot = self.slots.get(uri)?;
        Some(self.load_graph().program_of(slot))
    }

    /// Whether `other` runs in `program`.
    #[must_use]
    pub fn in_program(&self, program: &Program, other: &str) -> bool {
        self.slots
            .get(other)
            .is_some_and(|slot| program.members.contains(slot))
    }

    /// Whether a command defined in `definers` is evidence for an error in
    /// `uri`: one of them runs with it, or nothing says what does (#3628).
    /// Definers outside the program are dropped when one is inside.
    pub(crate) fn keep_evidence<T>(
        &self,
        uri: &str,
        program: Option<&Program>,
        definers: &mut Vec<T>,
        definer: impl Fn(&T) -> &str,
    ) -> bool {
        let Some(program) = program else {
            return true;
        };
        let runs_here = |d: &T| self.in_program(program, definer(d));
        if definers.iter().any(|d| definer(d) != uri && runs_here(d)) {
            definers.retain(runs_here);
            return true;
        }
        program.is_unstated()
    }

    /// The files `uri` loads when it runs, in the order they start: `source`
    /// and `package require` at its load level, in the files these load, and
    /// in the procedures they call. A package's files are those that provide
    /// it; `pkgIndex.tcl` itself is left out. See
    /// [`Program::loads_unplaced`] for whether the list may be incomplete.
    #[must_use]
    pub fn loaded_files(&self, uri: &str, registry: &tcl_registry::CommandRegistry) -> Vec<&str> {
        let Some(&entry) = self.slots.get(uri) else {
            return Vec::new();
        };
        let uris: HashMap<usize, &str> = (self.slots.iter())
            .map(|(uri, &slot)| (slot, uri.as_str()))
            .collect();
        let run = self.programs(registry).run(entry);
        run.order.iter().map(|slot| uris[slot]).collect()
    }

    /// What runs in the programs of this index, to ask about many files.
    #[must_use]
    pub fn programs<'a>(&'a self, registry: &'a tcl_registry::CommandRegistry) -> Programs<'a> {
        let registrars = (self.package_ifneededs())
            .filter_map(|package| self.slots.get(&package.uri).copied())
            .collect();
        Programs {
            index: self,
            registry,
            graph: self.load_graph(),
            registrars,
            scripts: RefCell::default(),
            runs: RefCell::default(),
            importable: RefCell::default(),
        }
    }

    /// [`Programs::loaded_imports`] for each of `documents`, given with their
    /// dialects, where there are any. The answer is kept until the index, the
    /// documents or `packs` change.
    #[must_use]
    pub fn imports_of(
        &self,
        documents: Vec<(String, String)>,
        packs: u64,
        registry_of: impl Fn(&str) -> Option<Arc<tcl_registry::CommandRegistry>>,
    ) -> Arc<HashMap<String, Vec<(String, String)>>> {
        let kept = self.imports.get_or_build(Default::default);
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((for_packs, for_documents, imports)) = &*kept
            && *for_packs == packs
            && *for_documents == documents
        {
            return Arc::clone(imports);
        }
        let registries: HashMap<&str, _> = (documents.iter())
            .map(|(_, dialect)| dialect.as_str())
            .collect::<HashSet<_>>()
            .into_iter()
            .filter_map(|dialect| Some((dialect, registry_of(dialect)?)))
            .collect();
        let programs: HashMap<&str, _> = (registries.iter())
            .map(|(&dialect, registry)| (dialect, self.programs(registry)))
            .collect();
        let imports: HashMap<_, _> = (documents.iter())
            .filter_map(|(uri, dialect)| {
                let imports = programs.get(dialect.as_str())?.loaded_imports(uri);
                (!imports.is_empty()).then(|| (uri.clone(), imports))
            })
            .collect();
        let imports = Arc::new(imports);
        *kept = Some((packs, documents, Arc::clone(&imports)));
        imports
    }

    /// [`Programs::loaded_imports`] for one file.
    #[must_use]
    pub fn loaded_imports(
        &self,
        uri: &str,
        registry: &tcl_registry::CommandRegistry,
    ) -> Vec<(String, String)> {
        self.programs(registry).loaded_imports(uri)
    }

    /// The commands that a document defines, without the leading `::`.
    fn defined_in(&self, slot: usize) -> impl Iterator<Item = &str> {
        let doc = &self.docs[slot];
        let links = doc.command_links.iter();
        (doc.procs.iter().map(|p| p.qualified_name.as_str()))
            .chain(doc.classes.iter().map(|c| c.qualified_name.as_str()))
            .chain((links.filter(|l| l.import_gate.is_none())).map(|l| &*l.linked_qname))
            .map(|name| name.trim_start_matches("::"))
    }
}

impl<'a> Programs<'a> {
    /// The scripts that run when `entry` does.
    fn run(&self, entry: usize) -> Rc<Run> {
        if let Some(run) = self.runs.borrow().get(&entry) {
            return Rc::clone(run);
        }
        let mut loading_procs: HashMap<&str, (usize, Span)> = HashMap::new();
        let mut run = Run::default();
        let mut seen = HashSet::from([entry]);
        let start = |slot: usize, procs: &mut HashMap<_, _>| {
            let scripts = self.scripts(slot);
            procs.extend(
                scripts
                    .procs
                    .iter()
                    .map(|&(name, body)| (name, (slot, body))),
            );
            (scripts, None, 0)
        };
        let mut running: Vec<(Rc<Scripts>, Option<Span>, usize)> =
            vec![start(entry, &mut loading_procs)];
        while let Some((scripts, body, next)) = running.last_mut() {
            let event = (scripts.events.get(body)).and_then(|events| events.get(*next).copied());
            *next += 1;
            match event {
                None => {
                    running.pop();
                }
                Some(Event::Load(child)) => {
                    if !self.registrars.contains(&child) && seen.insert(child) {
                        running.push(start(child, &mut loading_procs));
                        run.order.push(child);
                    }
                }
                Some(Event::Call(candidates)) => {
                    let body = candidates
                        .iter()
                        .find_map(|c| loading_procs.get(c.as_str()));
                    if let Some(&(slot, body)) = body
                        && run.called.insert((slot, body))
                    {
                        running.push((self.scripts(slot), Some(body), 0));
                    }
                }
            }
        }
        let run = Rc::new(run);
        self.runs.borrow_mut().insert(entry, Rc::clone(&run));
        run
    }

    /// The registry commands that `uri` has under a bare name through an
    /// import that isn't at its own load level, as `(bare name, command)`:
    /// `test` and `tcltest::test` where a helper it loads runs
    /// `namespace import ::tcltest::*`, at the helper's load level or in a
    /// procedure that is called, or where the files that load `uri` do. A name
    /// that `uri` or one of the files defines itself is left out.
    #[must_use]
    pub fn loaded_imports(&self, uri: &str) -> Vec<(String, String)> {
        let Some(&entry) = self.index.slots.get(uri) else {
            return Vec::new();
        };
        let mut imported = self.loader_imports(entry);
        if !self.graph.loads[entry].is_empty()
            || (self.index.docs[entry].global_imports()).any(|import| import.body.is_some())
        {
            let run = self.run(entry);
            imported.extend(self.run_imports(entry, &run, false));
        }
        (imported.into_iter())
            .map(|(name, command)| (name.to_owned(), command.to_owned()))
            .collect()
    }

    /// The commands imported when `entry` runs, those imported at its own load
    /// level only with `own`.
    fn run_imports(&self, entry: usize, run: &Run, own: bool) -> Imported<'a> {
        let mut imported = BTreeMap::new();
        for slot in run.order.iter().copied().chain([entry]) {
            for import in self.index.docs[slot].global_imports() {
                let runs = import.body.map_or(own || slot != entry, |body| {
                    run.called.contains(&(slot, body))
                });
                if !runs {
                    continue;
                }
                imported.extend(self.importable(import.source, import.pattern).iter());
            }
        }
        for slot in run.order.iter().copied().chain([entry]) {
            for name in self.index.defined_in(slot) {
                imported.remove(name);
            }
        }
        imported
    }

    /// The imported commands that `entry` gets from the files that load it,
    /// when it gets them from every program it is in: `test` in a file of tests
    /// that a main file runs with `source`. A file that calls none of them, or
    /// imports what it calls itself, has no use for them. Any other gets all,
    /// because the script of a test shows its calls only once `test` is known.
    fn loader_imports(&self, entry: usize) -> Imported<'a> {
        let graph = &self.graph;
        if graph.parents[entry].is_empty() {
            return BTreeMap::new();
        }
        let mut called: HashSet<&str> = (self.index.docs[entry].invocations.iter())
            .map(|call| call.name.as_str())
            .filter(|name| !name.contains("::") && self.registry.specs(name).is_empty())
            .collect();
        for name in self.index.defined_in(entry) {
            called.remove(name);
        }
        let own = (self.index.docs[entry].global_imports()).filter(|import| import.body.is_none());
        for import in own {
            for name in self.importable(import.source, import.pattern).keys() {
                called.remove(name);
            }
        }
        if called.is_empty() || !self.registry.has_importable(&called) {
            return BTreeMap::new();
        }
        let loaders = closure([entry], |slot| graph.parents[slot].iter().copied()).0;
        let mains = loaders.iter().copied().filter(|&slot| slot != entry);
        let mut mains: Vec<usize> = mains
            .filter(|&slot| graph.parents[slot].iter().all(|loader| *loader == slot))
            .collect();
        mains.sort_unstable();
        let mut common: Option<BTreeMap<&str, &str>> = None;
        for main in mains {
            let run = self.run(main);
            if !run.order.contains(&entry) {
                continue;
            }
            let mut imported = self.run_imports(main, &run, true);
            if let Some(common) = &common {
                imported.retain(|name, command| common.get(name) == Some(command));
            }
            if !imported.keys().any(|name| called.contains(name)) {
                return BTreeMap::new();
            }
            common = Some(imported);
        }
        common.unwrap_or_default()
    }

    fn importable(&self, source: &'a str, pattern: &'a str) -> Rc<Imported<'a>> {
        let mut known = self.importable.borrow_mut();
        let commands = known.entry((source, pattern)).or_insert_with(|| {
            Rc::new((self.registry.importable_commands(source, pattern)).collect())
        });
        Rc::clone(commands)
    }

    fn scripts(&self, slot: usize) -> Rc<Scripts<'a>> {
        let mut known = self.scripts.borrow_mut();
        let scripts = known.entry(slot).or_insert_with(|| {
            Rc::new(Scripts {
                events: self.events(slot),
                procs: self.procs(slot),
            })
        });
        Rc::clone(scripts)
    }

    fn events(&self, slot: usize) -> HashMap<Option<Span>, Vec<Event<'a>>> {
        let loads = (self.graph.loads[slot].iter()).flat_map(|load| {
            let children = load.children.iter();
            children.map(|&child| (load.at, load.enclosing_body, Event::Load(child)))
        });
        let calls = self.index.docs[slot].invocations.iter().map(|call| {
            let event = Event::Call(&call.resolution_candidates);
            (call.range.start(), call.enclosing_body, event)
        });
        let mut all: Vec<_> = loads.chain(calls).collect();
        all.sort_by_key(|&(at, ..)| at);
        let mut events: HashMap<_, Vec<_>> = HashMap::new();
        for (_, body, event) in all {
            events.entry(body).or_default().push(event);
        }
        events
    }

    fn procs(&self, slot: usize) -> Vec<(&'a str, Span)> {
        let doc = &self.index.docs[slot];
        let mut procs = Vec::new();
        let bodies: HashSet<Span> = doc
            .sources
            .iter()
            .filter_map(|source| source.enclosing_body)
            .chain(doc.package_requires.iter().filter_map(|r| r.enclosing_body))
            .chain(doc.invocations.iter().filter_map(|i| i.enclosing_body))
            .chain(doc.glob_imports.iter().filter_map(|i| i.enclosing_body))
            .collect();
        // The name a body belongs to is the last one written before it.
        let mut names: Vec<(u32, Option<&str>)> = doc
            .procs
            .iter()
            .map(|p| (p.name_span.start(), Some(p.qualified_name.as_str())))
            .chain(doc.classes.iter().flat_map(|class| {
                class
                    .methods
                    .iter()
                    .map(|m| m.name_span)
                    .chain(class.constructor_spans.iter().copied())
                    .chain([class.name_span])
                    .map(|span| (span.start(), None))
            }))
            .collect();
        names.sort_unstable();
        let mut bodies: Vec<Span> = bodies.into_iter().collect();
        bodies.sort_unstable_by_key(|body| body.start());
        for body in bodies {
            let before = names.partition_point(|&(at, _)| at < body.start());
            if let Some((_, Some(name))) = before.checked_sub(1).map(|i| names[i]) {
                procs.push((name, body));
            }
        }
        procs
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use tcl_compiler::auto_path_eval::PathConstantWrite;

    use super::{WorkspaceIndex, written_file_name};

    fn resolve(
        parent: &str,
        raw: &str,
        is_literal: bool,
        writes: &[PathConstantWrite],
        imported: &HashMap<String, String>,
        before: Option<u32>,
    ) -> Option<String> {
        crate::source_graph::resolve_analysed_source_target(
            std::path::Path::new(parent),
            raw,
            is_literal,
            writes,
            imported,
            before,
        )
        .map(|path| path.display().to_string())
    }

    fn fold(
        parent: &str,
        writes: &[PathConstantWrite],
        imported: &HashMap<String, String>,
    ) -> HashMap<String, String> {
        tcl_compiler::auto_path_eval::fold_constant_assignments_with_imports(
            writes,
            Some(parent),
            imported,
            None,
        )
    }

    fn index(files: &[(&str, &str)]) -> WorkspaceIndex {
        let mut index = WorkspaceIndex::new();
        index.set_source_resolver(resolve, fold);
        for (uri, text) in files {
            let analysis = tcl_compiler::analyser::Analyser::new()
                .with_file_path(Some((*uri).to_owned()))
                .analyse(text, "tcl9.0")
                .clone();
            index.add_document(uri, &analysis);
        }
        index
    }

    fn registry() -> &'static tcl_registry::CommandRegistry {
        crate::registry_for_dialect("tcl9.0")
    }

    fn together(index: &WorkspaceIndex, a: &str, b: &str) -> bool {
        index.in_program(&index.program_of(a).unwrap(), b)
    }

    #[test]
    fn two_programs_sharing_a_library_stay_apart_3628() {
        let index = index(&[
            ("/w/app.tcl", "source util.tcl\n"),
            ("/w/other.tcl", "source util.tcl\n"),
            ("/w/util.tcl", "proc u {} {}\n"),
            ("/w/alone.tcl", "u\n"),
        ]);
        assert!(together(&index, "/w/app.tcl", "/w/util.tcl"));
        assert!(together(&index, "/w/util.tcl", "/w/app.tcl"));
        assert!(together(&index, "/w/util.tcl", "/w/other.tcl"));
        assert!(!together(&index, "/w/app.tcl", "/w/other.tcl"));
        assert!(!together(&index, "/w/alone.tcl", "/w/util.tcl"));
        assert!(index.program_of("/w/absent.tcl").is_none());
    }

    #[test]
    fn a_computed_source_links_every_file_of_its_name_3628() {
        let index = index(&[
            ("/w/a.tcl", "source $env(LIB)/util.tcl\n"),
            ("/w/b.tcl", "source [file join $env(LIB) util.tcl]\n"),
            ("/w/one/util.tcl", "proc u {} {}\n"),
            ("/w/two/util.tcl", "proc u {x} {}\n"),
            ("/w/c.tcl", "source [lindex $argv 0]\n"),
        ]);
        for from in ["/w/a.tcl", "/w/b.tcl"] {
            assert!(together(&index, from, "/w/one/util.tcl"), "{from}");
            assert!(together(&index, from, "/w/two/util.tcl"), "{from}");
            assert!(!index.program_of(from).unwrap().loads_unplaced(), "{from}");
        }
        assert!(index.program_of("/w/c.tcl").unwrap().loads_unplaced());
    }

    #[test]
    fn a_package_links_its_provider_and_its_index_3628() {
        let index = index(&[
            (
                "/w/app.tcl",
                "package require Tcl 9\npackage require store\n",
            ),
            (
                "/w/store/pkgIndex.tcl",
                "package ifneeded store 1.0 {source store.tcl; source more.tcl}\n",
            ),
            ("/w/store/store.tcl", "package provide store 1.0\n"),
            ("/w/store/more.tcl", "proc more {} {}\n"),
            ("/w/lost.tcl", "package require nowhere\n"),
        ]);
        assert!(together(&index, "/w/app.tcl", "/w/store/store.tcl"));
        assert!(together(&index, "/w/app.tcl", "/w/store/more.tcl"));
        assert!(!index.program_of("/w/app.tcl").unwrap().loads_unplaced());
        assert!(index.program_of("/w/lost.tcl").unwrap().loads_unplaced());
        assert_eq!(
            index.loaded_files("/w/app.tcl", registry()),
            ["/w/store/store.tcl"]
        );
    }

    #[test]
    fn loaded_files_follow_the_running_order_3628() {
        let index = index(&[
            (
                "/w/x.test",
                "proc helpers {} {\n    source [file join [file dirname [info script]] late.tcl]\n}\n\
                 proc unused {} {source never.tcl}\n\
                 source first.tcl\nhelpers\nsource last.tcl\n",
            ),
            (
                "/w/first.tcl",
                "source nested.tcl\nproc f {} {source called.tcl}\nf\n",
            ),
            ("/w/nested.tcl", ""),
            ("/w/called.tcl", "source first.tcl\n"),
            ("/w/late.tcl", ""),
            ("/w/last.tcl", ""),
            ("/w/never.tcl", ""),
        ]);
        assert_eq!(
            index.loaded_files("/w/x.test", registry()),
            [
                "/w/first.tcl",
                "/w/nested.tcl",
                "/w/called.tcl",
                "/w/late.tcl",
                "/w/last.tcl"
            ]
        );
    }

    #[test]
    fn commands_a_loaded_file_imports_3628() {
        let index = index(&[
            ("/w/a.test", "source tools.tcl\ntest a-1 {} {} {}\n"),
            (
                "/w/tools.tcl",
                "package require tcltest\nnamespace import ::tcltest::*\n",
            ),
            // Tcllib's way: the import is in a procedure that the file calls.
            ("/w/b.test", "source dev.tcl\nneed 2\n"),
            (
                "/w/dev.tcl",
                "proc need v {package require tcltest $v; namespace import ::tcltest::test}\n",
            ),
            ("/w/uncalled.test", "source dev.tcl\n"),
            ("/w/own.test", "source tools.tcl\nproc test args {}\n"),
            (
                "/w/inner.test",
                "namespace eval t {namespace import ::tcltest::*}\nsource empty.tcl\n",
            ),
            ("/w/empty.tcl", ""),
        ]);
        let environment = crate::environment_for_dialect("tcl9.0");
        let imports = |uri: &str| {
            index.loaded_imports(uri, environment.default_context_registry().commands())
        };
        let test = ("test".to_owned(), "tcltest::test".to_owned());
        assert!(imports("/w/a.test").contains(&test));
        assert!(imports("/w/a.test").len() > 10);
        assert_eq!(imports("/w/b.test"), std::slice::from_ref(&test));
        assert!(!imports("/w/own.test").contains(&test));
        for none in ["/w/uncalled.test", "/w/inner.test", "/w/tools.tcl"] {
            assert_eq!(imports(none), [], "{none}");
        }
    }

    #[test]
    fn commands_the_files_that_load_a_file_import() {
        let main = "package require tcltest\nnamespace import ::tcltest::*\nsource lib.tcl\n";
        let index = index(&[
            ("/w/main.tcl", &format!("{main}source a.test\n")),
            ("/w/lib.tcl", "customMatch near cmp\nproc cmp {a b} {}\n"),
            ("/w/a.test", "test a-1 {} {} {}\nsource deep.test\n"),
            ("/w/deep.test", "namespace eval n {test b-1 {} {} {}}\n"),
            (
                "/w/self.test",
                "if {$x} {namespace import ::tcltest::*}\ntest c-1 {} {} {}\n",
            ),
            ("/w/quiet.tcl", "puts x\n"),
            ("/w/own.tcl", "proc test args {}\ntest a\n"),
            (
                "/w/other.tcl",
                &format!("{main}source quiet.tcl\nsource own.tcl\nsource self.test\n"),
            ),
            // One of the two programs has a `test` of its own.
            ("/w/app.tcl", "proc test args {}\nsource both.tcl\n"),
            ("/w/suite.tcl", &format!("{main}source both.tcl\n")),
            ("/w/both.tcl", "test a\n"),
        ]);
        let environment = crate::environment_for_dialect("tcl9.0");
        let imports = |uri: &str| {
            index.loaded_imports(uri, environment.default_context_registry().commands())
        };
        let test = ("test".to_owned(), "tcltest::test".to_owned());
        for some in ["/w/a.test", "/w/deep.test"] {
            assert!(imports(some).contains(&test), "{some}");
            assert!(imports(some).len() > 10, "{some}");
        }
        // `own.tcl` defines `test` in the other program that loads this file.
        let lib = imports("/w/lib.tcl");
        assert!(lib.len() > 10 && !lib.contains(&test));
        for none in [
            "/w/main.tcl",
            "/w/self.test",
            "/w/quiet.tcl",
            "/w/own.tcl",
            "/w/both.tcl",
        ] {
            assert!(imports(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn the_file_name_a_path_ends_in() {
        for (raw, name) in [
            ("$dir/util.tcl", Some("util.tcl")),
            ("[file join $dir util.tcl]", Some("util.tcl")),
            (
                "[file join [file dirname [info script]] a b.tcl]",
                Some("b.tcl"),
            ),
            ("[file join $dir $name.tcl]", None),
            ("$argv", None),
            ("[lindex $argv 0]", Some("0")),
        ] {
            assert_eq!(written_file_name(raw), name, "{raw}");
        }
    }

    /// A copy shares what the index computed, until one of them changes.
    #[test]
    fn kept_imports_follow_the_changes_of_each_copy() {
        const HELPER: &str = "package require tcltest\nnamespace import ::tcltest::*\n";
        let environment = crate::environment_for_dialect("tcl9.0");
        let commands = Arc::clone(environment.default_context_registry().commands());
        let imports = |index: &WorkspaceIndex| {
            let documents = vec![("/w/a.test".to_owned(), "tcl9.0".to_owned())];
            index.imports_of(documents, 0, |_| Some(Arc::clone(&commands)))
        };
        let analysis = |text: &str| {
            let mut analyser = tcl_compiler::analyser::Analyser::new();
            analyser.analyse(text, "tcl9.0").clone()
        };
        let live = index(&[
            ("/w/help.tcl", HELPER),
            ("/w/a.test", "source help.tcl\ntest a-1 {} {}\n"),
        ]);
        let mut copy = live.clone();
        let first = imports(&copy);
        assert!(first.contains_key("/w/a.test"));
        assert!(Arc::ptr_eq(&first, &imports(&live)));

        copy.replace_document("/w/help.tcl", &analysis("package require tcltest\n"));
        assert!(imports(&copy).is_empty());
        assert!(Arc::ptr_eq(&first, &imports(&live)));
        copy.replace_document("/w/help.tcl", &analysis(HELPER));
        assert_eq!(imports(&copy), first);
        copy.remove_document("/w/help.tcl");
        assert!(imports(&copy).is_empty());
        copy.add_document("/w/help.tcl", &analysis(HELPER));
        assert_eq!(imports(&copy), first);
    }

    /// A new file that defines nothing still gets an entry in the kept graph.
    #[test]
    fn an_empty_new_file_can_be_asked_for_its_imports() {
        let analysis = tcl_compiler::analyser::Analyser::new()
            .analyse("", "")
            .clone();
        for has_free_slot in [false, true] {
            let mut live = index(&[("/w/a.tcl", "source b.tcl\n"), ("/w/old.tcl", "")]);
            if has_free_slot {
                live.remove_document("/w/old.tcl");
            }
            let ask = |index: &WorkspaceIndex, uri: &str| index.loaded_imports(uri, registry());
            assert!(ask(&live.clone(), "/w/a.tcl").is_empty());
            live.replace_document("/w/b.tcl", &analysis);
            let copy = live.clone();
            assert!(ask(&copy, "/w/b.tcl").is_empty());
            assert!(together(&copy, "/w/a.tcl", "/w/b.tcl"));
        }
    }
}
