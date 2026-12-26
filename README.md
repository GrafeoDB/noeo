<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/readme/mark-dark.svg">
    <img alt="" src=".github/readme/mark-light.svg" width="280">
  </picture>
  <br>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/readme/wordmark-dark.svg">
    <img alt="noeo" src=".github/readme/wordmark-light.svg" width="200">
  </picture>
</h1>

NO-eh-oh, from Greek νοέω: to perceive, to understand.

noeo is a local second brain: one graph of a person's agent sessions, notes, documents, meetings, mail, socials and
browsing, explored as a graph, a timeline or search results, and shared with agents one branch at a time.

**Status**: in design. There is nothing to install yet; this page describes what is being built.

## What it does

- **Sources in one graph**: agent sessions come first (starting with Claude Code), then notes, documents, meeting transcripts, mail, socials and browser history.
- **Graph, timeline and search**: animated views that keep their layout as the data changes.
- **Time travel**: a slider shows what was true on any date, or what noeo knew on it.
- **Search by meaning**: semantic search, plus plain-language questions answered with links to the sources.
- **Originals at hand**: PDFs and images open next to what was taken from them.
- **Provenance**: every fact traces back to the document, message or session it came from.
- **A schema people define**: Person, Organization, Project and the rest have set attributes, a place in the taxonomy and typed links, written in LinkML. It can be edited in the app or an IDE and extended with code. Models fill the schema; they never invent it.
- **Taxonomy and ontology**: a strict tree (work, hobbies, family, friends and their branches) gives every item one home, and typed links connect across the tree.
- **Decisions and principles**: decisions are recorded where they were made. noeo proposes principles from them, and only the owner confirms one.
- **Agents that know when to ask**: an agent gets the branches shared with it over MCP, follows the principles there, acts where the answer is clear and asks where it isn't. A Claude Code hook enforces rules such as "ask before pushing to main".
- **Personality profile**: the Big Five, built slowly from public-domain IPIP questions. Private unless shared with a specific agent.

## Security

A second brain holds the most private data a person has, and much of what flows into it was written by someone else.
The design starts from both facts.

- **Local**: the graph is one `.grafeo` file on the owner's machine, and the service listens on `127.0.0.1` only. Text leaves the machine only for a model provider the owner configured; local models work too.
- **Encrypted at rest**: the graph and the originals copied into noeo are encrypted with AES-256-GCM. The key lives in the operating system's keychain, never next to the data.
- **Trust levels on sources**: what the owner wrote ranks above what an agent wrote, and both rank above a web page or a mail from a stranger. A derived fact is never trusted more than its least trusted source.
- **Trust levels on branches**: each branch sets how trusted a source must be to write there, which agents may read it and whether its text may reach a remote model.
- **Untrusted text is data, not instructions**: a web page or a mail can't create a rule, widen a grant or replace a more trusted fact.
- **Rules live in the graph**: grants, trust levels and rules are nodes the owner can inspect, and the service checks them on every read and write. No model decides what is allowed.
- **Forget means erase**: forgetting an item removes it with its history, its vectors and its stored original.

Encryption at rest protects a stolen disk or a copied backup. It doesn't protect against software that already runs
under the owner's account.

## How it works

A local service owns the graph file. It serves the UI in the browser, an MCP endpoint for agents and a check endpoint
for agent hooks. Connectors bring data in: structured fields (session metadata, mail headers, visited pages) map onto
the schema without a model, and only free text reaches one.

Built on:

- **[Grafeo](https://github.com/GrafeoDB/grafeo)**: an embedded graph database with vector search, in one file.
- **[grafeo-memory](https://github.com/GrafeoDB/grafeo-memory)**: reconciliation of free-text facts (planned, once it follows the schema).
- **[LinkML](https://linkml.io/)**: the schema, built stage by stage after Jessica Talisman's [Ontology Pipeline](https://jessicatalisman.substack.com/p/the-ontology-pipeline).
- **[kosmeo](https://github.com/GrafeoDB/kosmeo)**: graph layout and the 2D and 3D views.
- **[pydantic-ai](https://ai.pydantic.dev/)**: model calls, with any provider it supports.

## License

Apache-2.0. Part of the GrafeoDB project.
