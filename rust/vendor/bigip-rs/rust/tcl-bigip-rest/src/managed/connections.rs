// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
// SPDX-License-Identifier: MIT

use tcl_bigip::value::IPAddress;

use crate::{
    api::{self, Api},
    profile::{ConnectionLeg, Counter},
    transport::Transport,
};

use super::ReadError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConnectionQuery {
    /// The port to which the external client connected.
    pub listener_port: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConnectionTable {
    pub query: ConnectionQuery,
    pub connections: Vec<Connection>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Connection {
    pub client: Endpoint,
    pub listener: Endpoint,
    pub appliance: Option<Endpoint>,
    pub origin: Option<Endpoint>,
    pub client_leg: LegCounters,
    pub origin_leg: LegCounters,
    pub ip_protocol: Option<u8>,
    pub idle_seconds: Option<Counter>,
    pub slot: Option<String>,
    pub tmm: Option<Counter>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Endpoint {
    pub address: IPAddress,
    pub port: Option<u16>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LegCounters {
    /// Relative to the appliance on this leg.
    pub bytes_received: Option<Counter>,
    pub bytes_sent: Option<Counter>,
    pub packets_received: Option<Counter>,
    pub packets_sent: Option<Counter>,
}

/// Shared connection-table interface. Drivers own filter encoding and leg naming.
pub trait ConnectionDriver {
    /// # Errors
    /// Returns a transport, access or invalid response error.
    fn connection_table(&self, query: ConnectionQuery) -> Result<ConnectionTable, ReadError>;
}

impl<T: Transport> ConnectionDriver for Api<T> {
    fn connection_table(&self, query: ConnectionQuery) -> Result<ConnectionTable, ReadError> {
        let snapshot = self
            .connections(query.listener_port)
            .map_err(crate::appliance::Error::from)?;
        let connections = snapshot
            .connections
            .into_iter()
            .map(|row| {
                let required = |endpoint: Option<Endpoint>| {
                    endpoint
                        .ok_or_else(|| api::Error::Response("missing client-leg address".into()))
                };
                let client = required(endpoint(
                    row.client_side.client_address.as_deref(),
                    row.client_side.client_port,
                )?)?;
                let listener = required(endpoint(
                    row.client_side.server_address.as_deref(),
                    row.client_side.server_port,
                )?)?;
                let appliance = endpoint(
                    row.server_side.client_address.as_deref(),
                    row.server_side.client_port,
                )?;
                let origin = endpoint(
                    row.server_side.server_address.as_deref(),
                    row.server_side.server_port,
                )?;
                let ip_protocol = row
                    .protocol
                    .map(|value| u8::try_from(value.0))
                    .transpose()
                    .map_err(|_| api::Error::Response("invalid IP protocol number".into()))?;
                Ok::<_, api::Error>(Connection {
                    client,
                    listener,
                    appliance,
                    origin,
                    ip_protocol,
                    client_leg: counters(&row.client_side),
                    origin_leg: counters(&row.server_side),
                    idle_seconds: row.idle_seconds,
                    slot: row.slot,
                    tmm: row.tmm,
                })
            })
            .collect::<Result<_, _>>()
            .map_err(crate::appliance::Error::from)?;
        Ok(ConnectionTable {
            query,
            connections,
            warning: snapshot.warning,
        })
    }
}

fn endpoint(address: Option<&str>, port: Option<u16>) -> Result<Option<Endpoint>, api::Error> {
    address
        .map(|address| {
            IPAddress::parse(address)
                .map(|address| Endpoint { address, port })
                .map_err(|error| api::Error::Response(error.to_string()))
        })
        .transpose()
}

fn counters(leg: &ConnectionLeg) -> LegCounters {
    LegCounters {
        bytes_received: leg.bytes_in,
        bytes_sent: leg.bytes_out,
        packets_received: leg.packets_in,
        packets_sent: leg.packets_out,
    }
}
