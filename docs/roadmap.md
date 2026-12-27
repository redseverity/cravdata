# Roadmap e decisões

## Entregue

- Migração da CLI/configuração de C para Rust.
- Parser próprio e validação centralizada.
- Cálculo checked da cardinalidade do keyspace em `u128`.
- Validação de alfabeto Unicode não vazio e sem símbolos repetidos.
- Benchmark CPU paralelo com particionamento determinístico.
- Limite de trabalho configurável para execuções reproduzíveis.
- Relatório com cardinalidade, iterações, workers, tempo e checksum.
- Testes unitários e de integração.

## Próximas etapas

1. Adicionar cancelamento cooperativo e métricas de progresso.
2. Melhorar benchmarks: warm-up, múltiplas amostras, mediana e throughput.
3. Comparar escalabilidade por quantidade de threads e tamanhos de carga.
4. Adicionar documentação de profiling com perf/flamegraph.
5. Avaliar otimizações após medir gargalos reais.
6. Revisar separadamente qualquer expansão de escopo para análise criptográfica.

## Limites explícitos

O motor atual não emite candidatos de senha, não verifica hashes de credenciais, não tenta autenticação e não descriptografa arquivos. O benchmark mede apenas uma carga sintética de CPU e não deve ser interpretado como taxa de cracking.

## Decisões

- Rust stable, edition 2024.
- Ownership padrão e `unsafe` proibido.
- Sem dependências externas desnecessárias.
- Paralelismo com `std::thread::scope`.
- Overflow tratado explicitamente.
- Não alegar ganho de performance sem comparação reproduzível.
