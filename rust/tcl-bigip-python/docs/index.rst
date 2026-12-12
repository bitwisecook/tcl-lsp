BIG-IP Python bindings
======================

Build the PyO3 wheel with ``maturin develop --manifest-path
rust/tcl-bigip-python/Cargo.toml``. In that environment run
``sphinx-build -b html rust/tcl-bigip-python/docs /tmp/bigip-python-manual``.

.. code-block:: python

   from f5orchestrator import Graph, invoke

   response = invoke("monitor_policy", "min 1 of { /Common/tcp /Common/https }")
   graph = Graph.from_archive("east.ucs", format="ucs", authority="east")
   print(graph.virtual_server("/Common/checkout").destination.address)

``invoke`` runs in-process and returns a result or error envelope. The typed
graph uses Python ipaddress values. FixtureRollout supports promotion and
rollback entirely in memory. See the package README for the fixture example.


API reference
-------------

.. autosummary::
   :toctree: api
   :nosignatures:

   f5orchestrator.Endpoint
   f5orchestrator.FixtureRollout
   f5orchestrator.Graph
   f5orchestrator.GraphObject
   f5orchestrator.ManagedObjectId
   f5orchestrator.Pool
   f5orchestrator.PoolLink
   f5orchestrator.PoolMember
   f5orchestrator.PoolMonitorMode
   f5orchestrator.PoolMonitorPolicy
   f5orchestrator.RolloutMode
   f5orchestrator.RolloutOutcome
   f5orchestrator.TrafficWeights
   f5orchestrator.UnresolvedReferenceError
   f5orchestrator.VirtualServer
   f5orchestrator.WriteReceipt
   f5orchestrator.invoke

Examples
--------

Follow the package README to read an archive or rehearse a promotion and
rollback. The individual class pages link each public property and method.
