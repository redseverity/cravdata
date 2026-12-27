# cravdata

Projeto de estudo focado em operações CPU-bound, geração de candidatos e experimentos criptográficos offline em ambientes controlados.

> Uso exclusivo em laboratórios próprios, CTFs e avaliações explicitamente autorizadas.

## Estado atual

Esta revisão migra a camada funcional existente de CLI/configuração de C para Rust. O código C anterior implementava roteamento, parsing, validação e exibição de configurações; **não continha motor de geração, verificação de hashes ou análise de arquivos**. A migração preserva o comportamento implementado sem declarar um motor inexistente.

## Requisitos e build

Rust stable e Cargo (edition 2024).

~~~bash
cargo build --release
cargo run --release -- --help
make build
make start
make test
make lint
make fmt-check
make clean
~~~

Binário: target/release/cravdata.

## Interface

~~~text
cravdata [options]
cravdata hash [options] <target_hash>
cravdata file [options] <target_file>
~~~

| Opção | Descrição | Padrão / limite |
|---|---|---|
| -m, --min | Comprimento mínimo | 1; 1–1000 |
| -x, --max | Comprimento máximo | 3; 1–1000 |
| -t, --threads | Número de threads | 1; 1–256 |
| -c, --charset | Conjunto de caracteres | obrigatório |
| -v, --verbose | Exibe configurações | desativado |
| -h, --help | Ajuda do modo | — |
| -1, --md5 | Tipo MD5 | somente hash |

Exemplos de parsing/configuração:

~~~bash
./target/release/cravdata --charset abc --verbose
./target/release/cravdata hash --md5 --charset abc 098f6bcd4621d373cade4e832627b4f6
./target/release/cravdata file --min 1 --max 4 --charset abc ./sample.enc
~~~

Esses comandos validam e configuram a CLI; **não executam** cracking nem descriptografam arquivos.

## Qualidade

~~~bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release
~~~

O crate proíbe unsafe no código da aplicação. Usa ownership, Option, Result e validação centralizada; não há dependências externas nesta etapa.

Consulte docs/ para arquitetura, CLI, desenvolvimento e roadmap.
