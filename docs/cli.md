# CLI e configuração

## Modos
- default: configuração de geração; não aceita argumento posicional.
- hash: exige target_hash.
- file: exige target_file.

Todos os modos exigem charset. md5 só é aceito em hash.

## Opções
| Longa | Curta | Regra |
|---|---|---|
| --min | -m | inteiro entre 1 e 1000 |
| --max | -x | inteiro entre 1 e 1000 |
| --threads | -t | inteiro entre 1 e 256 |
| --charset | -c | string não vazia |
| --verbose | -v | flag booleana |
| --help | -h | imprime ajuda |
| --md5 | -1 | somente hash |

Abreviações de opções longas são rejeitadas. A forma --option=value é aceita.

## Exemplos
~~~bash
cravdata --charset abc123 --min 1 --max 5 --threads 4 --verbose
cravdata hash --md5 --charset abc123 <hash>
cravdata file --charset abc123 <arquivo>
cravdata hash --help
~~~

A CLI atual apenas valida e exibe configuração; não lê o conteúdo do arquivo nem calcula hashes.
