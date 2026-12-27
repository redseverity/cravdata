# cravdata

Ferramenta Rust para experimentos CPU-bound e benchmarks determinísticos de espaços combinatórios em ambiente local.

> Uso acadêmico em laboratórios próprios, CTFs e avaliações autorizadas.

## Estado atual

A camada CLI foi migrada de C para Rust. O núcleo atual calcula o tamanho do keyspace e executa um benchmark limitado, paralelo e determinístico. Ele **não gera nem imprime candidatos**, não verifica credenciais e não descriptografa arquivos.

## Requisitos

Rust stable e Cargo (edition 2024).

## Build e qualidade

```bash
cargo build --release
cargo run --release -- --help
cargo test
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
make build
make test
make clean
```

Binário: `target/release/cravdata`.

## Uso

```bash
# Benchmark padrão: até 1 milhão de iterações
./target/release/cravdata --charset abc123

# Limitar o intervalo e aumentar paralelismo
./target/release/cravdata --charset abc123 --min 1 --max 6 --threads 4 --iterations 5000000 --verbose

# Ajuda
./target/release/cravdata --help
```

| Opção | Descrição | Padrão / limite |
|---|---|---|
| `-m, --min` | Comprimento mínimo | 1; 1–1000 |
| `-x, --max` | Comprimento máximo | 3; 1–1000 |
| `-t, --threads` | Workers | 1; 1–256 |
| `-c, --charset` | Símbolos Unicode únicos | obrigatório |
| `-n, --iterations` | Limite de iterações do benchmark | 1.000.000; maior que zero |
| `-v, --verbose` | Exibe configuração efetiva | desativado |
| `-h, --help` | Ajuda | — |

O total do keyspace é calculado como:

`N = Σ(base^k), para k = min ... max`

A execução do benchmark é limitada por `--iterations` e particionada em faixas contíguas entre os workers. O checksum independe da quantidade de workers para a mesma configuração e limite.

## Modos reservados

Os comandos `hash` e `file` continuam reconhecidos pelo parser para compatibilidade da CLI, mas sua execução não está implementada. O programa informa isso explicitamente em vez de simular uma operação.

## Arquitetura

- `cli`: parsing e validação de argumentos.
- `config`: configuração e invariantes.
- `engine`: cardinalidade e benchmark paralelo.
- `ui`: ajuda e apresentação de resultados.
- `tests`: testes de integração da CLI.

O código proíbe `unsafe` e não depende de crates externos nesta etapa. Consulte `docs/` para arquitetura, decisões e roadmap.
