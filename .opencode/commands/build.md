---
description: Compiler Moskito, lancer clippy et la suite de tests — résultat en tête
---

Compile `moskito-app`, lance clippy (0 avertissement) puis les tests du workspace.
Si quelque chose est en échec, corrige avant de conclure ; sinon confirme en une phrase.

!`~/.cargo/bin/cargo build --release -p moskito-app 2>&1 | tail -3 && ~/.cargo/bin/cargo clippy --workspace --all-targets -- -D warnings 2>&1 | tail -3 && ~/.cargo/bin/cargo test --workspace 2>&1 | grep -E '^test result|FAILED|panicked'`
