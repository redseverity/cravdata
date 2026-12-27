# CLI e configuração

## Modo default

O modo default executa o benchmark determinístico do keyspace. Exige `--charset` e aceita:

| Opção | Regra |
|---|---|
| `-m, --min` | Inteiro entre 1 e 1000 |
| `-x, --max` | Inteiro entre 1 e 1000 |
| `-t, --threads` | Inteiro entre 1 e 256 |
| `-c, --charset` | String não vazia, sem símbolos Unicode repetidos |
| `-n, --iterations` | Inteiro positivo; padrão 1.000.000 |
| `-v, --verbose` | Exibe configuração efetiva |
| `-h, --help` | Exibe ajuda |

Exemplo:

```bash
cravdata --charset abc123 --min 1 --max 5 --threads 4 --iterations 250000 --verbose
```

## Modos reservados

`hash` e `file` continuam parseáveis por compatibilidade, mas sua execução retorna erro explícito de funcionalidade não implementada. A opção histórica `--md5` permanece restrita ao modo `hash`.

Abreviações de opções longas são rejeitadas. A forma `--option=value` é aceita.
