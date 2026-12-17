Both local gates passed on `b9d3cfe8031701d6d08807234ecd4f65d6325a85`. All 30 smoke tests and 25 focused compiler checks passed. The binary hashes show the fresh CLI and LSP used for the raw diagnostics.

The declaration controls match all 30 pinned native runs, 30 fresh CLI comparisons and six settled LSP comparisons. The restored variable stays clear after a global declared write, a declared write in the caller namespace, and a call to a declared empty-name command. Before-write and eager reads keep their original positions. There are zero suppressed W210 rows.

The planned dictionary input and array controls also repeat their 19 pinned, 19 CLI and four settled LSP comparisons at the expected positions.
