# Where the fresh blocks come from

**How they were chosen, written down before any block was read.** GitHub's search was asked, for 19 well-known public repositories, how many of their Markdown files hold a Mermaid block. The 12 below had some. The kinds and the contents were not looked at. Repositories of Mermaid itself and of other Mermaid engines were left out, since the library's authors test on those.

**The rule.** In each repository the files that the search finds are sorted by their path. Files are taken from the top until the repository has given 5 blocks or more. Every block of a file taken is kept, of whatever kind. Each repository gives its file at the commit named below.

kubernetes/website, modelcontextprotocol/modelcontextprotocol, backstage/backstage, open-telemetry/opentelemetry.io, argoproj/argo-cd, microsoft/semantic-kernel, dagster-io/dagster, apache/airflow, electron/electron, openai/openai-agents-python, cilium/cilium, pulumi/docs
