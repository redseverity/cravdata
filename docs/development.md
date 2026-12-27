# Desenvolvimento

Requisitos: Rust stable e Cargo (edition 2024). O projeto não depende de crates externos na engine.

## Comandos

```bash
cargo build --release
cargo test
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
```

O toolchain do sistema precisa ter os componentes `rustfmt` e `clippy`. Se os subcomandos não estiverem disponíveis, instale-os pela distribuição Rust usada no ambiente (rustup, quando instalado, ou pacote da distribuição).

## Convenções

- Preferir `Result` para falhas recuperáveis.
- Preferir `Option` para dados opcionais.
- Manter parsing sem efeitos colaterais.
- Não introduzir `unsafe`.
- Cobrir limites, overflow e erros com testes.
- Não otimizar sem benchmark reproduzível.
- Separar medição sintética de qualquer implementação criptográfica futura.

## Benchmark

A execução padrão é limitada por `--iterations` (1.000.000). Para comparar threads, mantenha charset, faixa e limite constantes e altere apenas `--threads`. Faça várias execuções e compare mediana/throughput; não conclua escalabilidade a partir de uma única amostra.

O checksum deve ser idêntico para a mesma configuração lógica, independentemente da quantidade de workers. O tempo decorrido naturalmente varia entre execuções.

## Perfis

Release usa otimização máxima, LTO thin, uma unidade de codegen e remoção de símbolos. Dev mantém informações de debug.
