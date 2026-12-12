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

use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::Arc,
};

use pyo3::{
    create_exception,
    exceptions::{PyLookupError, PyValueError},
    prelude::*,
    types::PyString,
};
use tcl_bigip::{
    Range,
    graph::{GraphContext, build_bigip_object_graph},
    model::ModelObject,
    parser::{driver::Placed, parse_bigip_conf},
    value::{Address, Destination, ListItemValue, ObjectPath},
};

use tcl_bigip_io::{PassphraseOptions, ucs::ConfigMember};
use tcl_bigip_rest::{
    archive::{ArchiveSnapshot, Format, Provenance},
    managed::MonitorPolicy,
};

create_exception!(f5orchestrator, UnresolvedReferenceError, PyLookupError);

struct Node {
    path: String,
    kind: String,
    object: Option<ModelObject>,
}

struct Edge {
    target: usize,
    property: String,
}

struct Snapshot {
    authority: String,
    provenance: Option<Provenance>,
    nodes: Vec<Node>,
    outgoing: Vec<Vec<Edge>>,
    by_path: BTreeMap<(String, String), usize>,
}

impl Snapshot {
    fn parse(source: &str, authority: String) -> PyResult<Self> {
        Self::from_sources(
            vec![ConfigMember {
                path: "snapshot.scf".into(),
                partition: "Common".into(),
                source: source.into(),
            }],
            authority,
        )
    }

    fn from_sources(members: Vec<ConfigMember>, authority: String) -> PyResult<Self> {
        let (sources, configs): (Vec<_>, Vec<_>) = members
            .into_iter()
            .map(|member| {
                let config = parse_bigip_conf(&member.source, &member.partition);
                ((member.path.clone(), member.source), (member.path, config))
            })
            .unzip();
        let configs_ref: Vec<_> = configs
            .iter()
            .map(|(uri, config)| (uri.clone(), config))
            .collect();
        let graph = build_bigip_object_graph(&sources, &configs_ref, &GraphContext::new());
        let mut objects: HashMap<_, HashMap<_, _>> = configs
            .into_iter()
            .map(|(uri, config)| {
                let by_range = config
                    .objects
                    .into_iter()
                    .filter_map(|placed| model_range(&placed).map(|range| (range, placed)))
                    .collect();
                (uri, by_range)
            })
            .collect();
        let mut nodes = Vec::new();
        let mut ids = HashMap::new();
        let mut by_path = BTreeMap::new();
        for (uri, source_nodes) in graph.nodes_by_uri {
            let mut placed_objects = objects.remove(&uri).unwrap_or_default();
            for node in source_nodes {
                let kind = node.kind.unwrap_or("unknown").to_owned();
                let placed = placed_objects.remove(&node.range);
                let path = placed
                    .as_ref()
                    .map_or_else(|| node.identifier, |placed| placed.full_path.clone());
                if placed.is_some()
                    && by_path
                        .insert((kind.clone(), path.clone()), nodes.len())
                        .is_some()
                {
                    return Err(PyValueError::new_err(format!("duplicate {kind} at {path}")));
                }
                ids.insert(node.node_id, nodes.len());
                nodes.push(Node {
                    path,
                    kind,
                    object: placed.map(|placed| placed.object),
                });
            }
        }
        let mut outgoing: Vec<Vec<Edge>> = (0..nodes.len()).map(|_| Vec::new()).collect();
        for edge in graph.edges {
            if let (Some(&source), Some(&target)) =
                (ids.get(&edge.source_id), ids.get(&edge.target_id))
            {
                outgoing[source].push(Edge {
                    target,
                    property: edge.via_property,
                });
            }
        }
        Ok(Self {
            authority,
            provenance: None,
            nodes,
            outgoing,
            by_path,
        })
    }

    fn find(&self, kind: &str, path: &str) -> PyResult<usize> {
        ObjectPath::parse_qualified(path)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        self.by_path
            .get(&(kind.to_owned(), path.to_owned()))
            .copied()
            .ok_or_else(|| PyLookupError::new_err(format!("{kind} {path} was not found")))
    }
}

fn model_range(placed: &Placed) -> Option<Range> {
    match &placed.object {
        ModelObject::VirtualServer(object) => object.range,
        ModelObject::Pool(object) => object.range,
        ModelObject::Rule(object) => object.range,
        _ => None,
    }
}

#[pyclass(frozen, module = "f5orchestrator")]
pub(crate) struct Graph(Arc<Snapshot>);

#[pymethods]
impl Graph {
    /// Build an immutable view of the supplied configuration text.
    #[staticmethod]
    #[pyo3(signature = (source, *, authority = "offline".to_owned()))]
    fn from_scf(source: &str, authority: String) -> PyResult<Self> {
        Snapshot::parse(source, authority).map(|snapshot| Self(Arc::new(snapshot)))
    }

    /// Open a supported archive and project its configuration members.
    #[staticmethod]
    #[pyo3(signature = (path, *, format, authority = "offline".to_owned(), passphrase = None))]
    fn from_archive(
        path: &Bound<'_, PyAny>,
        format: &str,
        authority: String,
        passphrase: Option<String>,
    ) -> PyResult<Self> {
        let format = match format {
            "scf" => Format::Scf,
            "ucs" => Format::Ucs,
            "qkview" => Format::Qkview,
            _ => return Err(PyValueError::new_err("expected scf, ucs or qkview")),
        };
        let options = PassphraseOptions {
            explicit: passphrase,
            allow_prompt: false,
            ..Default::default()
        };
        let path: PathBuf = path.extract()?;
        let archive = ArchiveSnapshot::open(&path, format, &options)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        let mut snapshot = Snapshot::from_sources(archive.sources, authority)?;
        snapshot.provenance = Some(archive.provenance);
        Ok(Self(Arc::new(snapshot)))
    }

    #[getter]
    fn archive_sha256(&self) -> Option<&str> {
        self.0
            .provenance
            .as_ref()
            .map(|provenance| provenance.sha256.as_str())
    }

    #[getter]
    fn archive_members(&self) -> Option<Vec<String>> {
        self.0
            .provenance
            .as_ref()
            .map(|provenance| provenance.members.clone())
    }

    fn virtual_server(&self, path: &str) -> PyResult<VirtualServer> {
        self.0
            .find("ltm_virtual", path)
            .map(|index| VirtualServer(self.object(index)))
    }

    fn pool(&self, path: &str) -> PyResult<Pool> {
        self.0
            .find("ltm_pool", path)
            .map(|index| Pool(self.object(index)))
    }

    /// Inspect the configured default pool reference, including unresolved links.
    fn pool_link(&self, virtual_server: &VirtualServer) -> PyResult<Option<PoolLink>> {
        self.check_snapshot(virtual_server)?;
        Ok(virtual_server.default_pool_link())
    }

    /// Follow visible pool links through the virtual and its rules or policies.
    fn pool_links(&self, virtual_server: &VirtualServer) -> PyResult<Vec<PoolLink>> {
        self.check_snapshot(virtual_server)?;
        let root = virtual_server.0.index;
        let mut links: Vec<_> = virtual_server.default_pool_link().into_iter().collect();
        let mut visited = HashSet::from([root]);
        let mut queue = VecDeque::from([root]);
        while let Some(parent) = queue.pop_front() {
            for edge in &self.0.outgoing[parent] {
                match self.0.nodes[edge.target].kind.as_str() {
                    "ltm_pool"
                        if parent != root
                            || !matches!(edge.property.as_str(), "pool" | "pool[]") =>
                    {
                        links.push(PoolLink::resolved(self.object(parent), edge));
                    }
                    "ltm_rule" | "ltm_policy" if visited.insert(edge.target) => {
                        queue.push_back(edge.target);
                    }
                    _ => {}
                }
            }
        }
        Ok(links)
    }

    /// Return distinct resolved pools, in first-link order.
    fn pools(&self, virtual_server: &VirtualServer) -> PyResult<Vec<Pool>> {
        let mut seen = HashSet::new();
        Ok(self
            .pool_links(virtual_server)?
            .iter()
            .filter_map(PoolLink::target)
            .filter(|pool| seen.insert(pool.0.index))
            .collect())
    }
}

impl Graph {
    fn object(&self, index: usize) -> GraphObject {
        GraphObject {
            snapshot: Arc::clone(&self.0),
            index,
        }
    }

    fn check_snapshot(&self, virtual_server: &VirtualServer) -> PyResult<()> {
        if Arc::ptr_eq(&self.0, &virtual_server.0.snapshot) {
            Ok(())
        } else {
            Err(PyValueError::new_err(
                "virtual server belongs to another graph snapshot",
            ))
        }
    }
}

#[pyclass(frozen, from_py_object, module = "f5orchestrator")]
#[derive(Clone)]
pub(crate) struct GraphObject {
    snapshot: Arc<Snapshot>,
    index: usize,
}

impl GraphObject {
    fn node(&self) -> &Node {
        &self.snapshot.nodes[self.index]
    }
}

#[pymethods]
impl GraphObject {
    #[getter]
    fn path(&self) -> &str {
        &self.node().path
    }

    #[getter]
    fn kind(&self) -> &str {
        &self.node().kind
    }

    #[getter]
    fn authority(&self) -> &str {
        &self.snapshot.authority
    }
}

#[pyclass(frozen, module = "f5orchestrator")]
pub(crate) struct VirtualServer(GraphObject);

#[pymethods]
impl VirtualServer {
    #[getter]
    fn path(&self) -> &str {
        self.0.path()
    }

    #[getter]
    fn destination(&self) -> Option<Endpoint> {
        let Some(ModelObject::VirtualServer(object)) = &self.0.node().object else {
            return None;
        };
        object.destination.clone().map(Endpoint)
    }

    #[getter]
    fn pool(&self) -> PyResult<Option<Pool>> {
        let Some(link) = self.default_pool_link() else {
            return Ok(None);
        };
        link.target().map(Some).ok_or_else(|| {
            UnresolvedReferenceError::new_err(format!(
                "default pool {} is unresolved",
                link.reference
            ))
        })
    }
}

impl VirtualServer {
    fn default_pool_link(&self) -> Option<PoolLink> {
        let Some(ModelObject::VirtualServer(object)) = &self.0.node().object else {
            return None;
        };
        if matches!(object.pool.as_str(), "" | "none") {
            return None;
        }
        let mut targets = self.0.snapshot.outgoing[self.0.index]
            .iter()
            .filter(|edge| {
                edge.property == "pool" && self.0.snapshot.nodes[edge.target].kind == "ltm_pool"
            });
        let target = targets
            .next()
            .filter(|_| targets.next().is_none())
            .map(|edge| edge.target);
        Some(PoolLink {
            parent: self.0.clone(),
            target_index: target,
            parent_prop: "pool".into(),
            reference: object.pool.clone(),
        })
    }
}

#[pyclass(frozen, module = "f5orchestrator")]
pub(crate) struct Pool(GraphObject);

#[pymethods]
impl Pool {
    #[getter]
    fn path(&self) -> &str {
        self.0.path()
    }

    #[getter]
    fn monitor_policy(&self) -> PyResult<Option<PoolMonitorPolicy>> {
        let Some(ModelObject::Pool(object)) = &self.0.node().object else {
            return Ok(None);
        };
        if object.monitor.is_empty() {
            return Ok(None);
        }
        MonitorPolicy::parse(&object.monitor)
            .map(|policy| Some(policy.into()))
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    #[getter]
    fn members(&self) -> Vec<PoolMember> {
        let Some(ModelObject::Pool(object)) = &self.0.node().object else {
            return Vec::new();
        };
        object
            .members
            .items
            .iter()
            .filter_map(|item| {
                let ListItemValue::PoolMember(member) = &item.value else {
                    return None;
                };
                let endpoint = Destination::parse(&member.name)
                    .ok()
                    .and_then(|mut endpoint| {
                        if let Some(address) = &member.address {
                            endpoint.address = address.clone();
                        } else if !matches!(endpoint.address, Address::Ip(_)) {
                            return None;
                        }
                        Some(Endpoint(endpoint))
                    });
                Some(PoolMember {
                    name: member.name.clone(),
                    endpoint,
                })
            })
            .collect()
    }
}

#[pyclass(frozen, eq, from_py_object, module = "f5orchestrator")]
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PoolMonitorMode {
    Inherit,
    Disabled,
    AllOf,
    AtLeast,
}

#[pyclass(frozen, module = "f5orchestrator")]
pub(crate) struct PoolMonitorPolicy {
    #[pyo3(get)]
    mode: PoolMonitorMode,
    #[pyo3(get)]
    minimum: Option<usize>,
    #[pyo3(get)]
    monitor_paths: Vec<String>,
}

impl From<MonitorPolicy> for PoolMonitorPolicy {
    fn from(policy: MonitorPolicy) -> Self {
        let (mode, minimum, monitors) = match policy {
            MonitorPolicy::Inherit => (PoolMonitorMode::Inherit, None, Vec::new()),
            MonitorPolicy::Disabled => (PoolMonitorMode::Disabled, None, Vec::new()),
            MonitorPolicy::AllOf(monitors) => (PoolMonitorMode::AllOf, None, monitors),
            MonitorPolicy::AtLeast { minimum, monitors } => {
                (PoolMonitorMode::AtLeast, Some(minimum), monitors)
            }
        };
        Self {
            mode,
            minimum,
            monitor_paths: monitors.iter().map(ToString::to_string).collect(),
        }
    }
}

#[pyclass(frozen, module = "f5orchestrator")]
pub(crate) struct PoolMember {
    #[pyo3(get)]
    name: String,
    endpoint: Option<Endpoint>,
}

#[pymethods]
impl PoolMember {
    #[getter]
    fn endpoint(&self) -> Option<Endpoint> {
        self.endpoint.clone()
    }
}

#[pyclass(frozen, from_py_object, module = "f5orchestrator")]
#[derive(Clone)]
pub(crate) struct Endpoint(Destination);

#[pymethods]
impl Endpoint {
    #[getter]
    fn address<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        match &self.0.address {
            Address::Ip(ip) => py
                .import("ipaddress")?
                .call_method1("ip_address", (ip.addr.to_string(),)),
            Address::Fqdn(name) => Ok(PyString::new(py, &name.to_string()).into_any()),
        }
    }

    #[getter]
    fn route_domain(&self) -> Option<u32> {
        self.0
            .route_domain
            .as_ref()
            .map(|domain| domain.id)
            .or(match &self.0.address {
                Address::Ip(ip) => ip.route_domain,
                Address::Fqdn(_) => None,
            })
    }

    #[getter]
    fn port(&self) -> Option<u16> {
        self.port_spelling().map(|_| self.0.port.port)
    }

    #[getter]
    fn port_spelling(&self) -> Option<&str> {
        (!self.0.port.spelling.is_empty()).then_some(&self.0.port.spelling)
    }

    #[getter]
    fn folder(&self) -> Option<String> {
        self.0.folder.as_ref().map(ToString::to_string)
    }
}

#[pyclass(frozen, module = "f5orchestrator")]
pub(crate) struct PoolLink {
    #[pyo3(get)]
    parent: GraphObject,
    target_index: Option<usize>,
    #[pyo3(get)]
    parent_prop: String,
    #[pyo3(get)]
    reference: String,
}

impl PoolLink {
    fn resolved(parent: GraphObject, edge: &Edge) -> Self {
        let reference = parent.snapshot.nodes[edge.target].path.clone();
        let parent_prop = if edge.property.starts_with("irule:") {
            "source".to_owned()
        } else {
            edge.property.clone()
        };
        Self {
            parent,
            target_index: Some(edge.target),
            parent_prop,
            reference,
        }
    }
}

#[pymethods]
impl PoolLink {
    #[getter]
    fn target(&self) -> Option<Pool> {
        self.target_index.map(|index| {
            Pool(GraphObject {
                snapshot: Arc::clone(&self.parent.snapshot),
                index,
            })
        })
    }
}
