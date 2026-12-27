# Arquitetura

## Fluxo

`argv → cli::parse → Settings::validate → engine::run_benchmark → ui::benchmark`

A CLI não contém lógica de cálculo. O motor recebe uma configuração própria e retorna um relatório estruturado.

## Módulos

- `cli`: parsing, modos e opções.
- `config`: configuração da aplicação e validação.
- `engine`: cardinalidade do keyspace, particionamento determinístico e benchmark paralelo.
- `ui`: ajuda, configuração efetiva e relatório.
- `main`: fronteira do processo e códigos de saída.

## Engine

A cardinalidade para um alfabeto com `b` símbolos e comprimentos entre `m` e `n` é:

`N = b^m + b^(m+1) + ... + b^n`

O cálculo usa operações checked em `u128`. O benchmark processa no máximo `--iterations` índices, distribuídos em intervalos contíguos e balanceados. Cada worker calcula um checksum de sua faixa; a combinação por XOR torna o resultado determinístico em diferentes quantidades de workers.

O benchmark é intencionalmente limitado: não materializa strings candidatas, não imprime segredos e não contém verificador de hashes ou descriptografador.

## Segurança e confiabilidade

- `unsafe_code = "forbid"`.
- Sem estado global mutável.
- Sem dependências externas na engine.
- Erros explícitos para alfabeto vazio, símbolos duplicados, faixa inválida e overflow.
- Threads limitadas por configuração e quantidade de trabalho.
- Nenhuma alegação de desempenho sem benchmark reproduzível.

## Limites atuais

Os modos hash/file são reconhecidos pela CLI, mas não executam análise de credenciais nem descriptografia. O benchmark mede o custo de uma carga determinística de CPU, não a velocidade de verificação de senhas.
