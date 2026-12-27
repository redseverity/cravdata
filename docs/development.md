# Desenvolvimento

Instale Rust stable e os componentes rustfmt e clippy. rust-toolchain.toml solicita esses componentes.

## Comandos
~~~bash
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release
~~~

## Convenções
- Preferir Result para falhas recuperáveis; evitar panic no fluxo normal.
- Preferir Option para dados opcionais.
- Não introduzir unsafe sem justificativa documentada e revisão.
- Manter parsing sem efeitos colaterais.
- Cobrir limites e erros com testes.
- Não otimizar sem benchmark reproduzível.

Release usa otimização máxima, LTO thin, uma unidade de codegen e remoção de símbolos. Dev mantém informações de debug.
