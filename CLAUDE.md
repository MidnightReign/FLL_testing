# FLL_testing

## Clean before committing to git

This repository is pushed to GitHub. Before every commit, make sure deployment scripts and directions
(`Innovation Project/innovation_client/deploy/`, `Innovation Project/innovation_client/docs/`, and any README) contain no real hostnames, IP
addresses, key file names, login names, passwords or tokens.

- Use placeholders, such as `waterwatch.example.com`.
- Real server settings go only in `Innovation Project/innovation_client/deploy/deploy.config.psd1`, which is git-ignored.
  Change `deploy.config.example.psd1` only with placeholder values.
- Never add default passwords to scripts or docs.
- Check `git diff --staged` before committing.
