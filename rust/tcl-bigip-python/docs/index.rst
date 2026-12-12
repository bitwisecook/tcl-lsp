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

.. autofunction:: f5orchestrator.invoke

.. autoclass:: f5orchestrator.Graph
   :members:

.. autoclass:: f5orchestrator.FixtureRollout
   :members:
