# Roadmap e decisões

## Entregue
- CLI Rust sem dependências externas.
- Modos default, hash e file.
- Flags curtas/longas e forma --flag=value.
- Validação de tipos, limites, argumentos obrigatórios e consistência.
- Ajuda específica por modo e painel verbose.
- Testes unitários do parser.
- Makefile, toolchain stable e documentação.

## Ainda não implementado
Estas capacidades eram objetivos descritos, mas não existiam na implementação C analisada:
- Gerador dinâmico de candidatos.
- Traversal determinístico de keyspace.
- Verificação de hashes.
- Análise/descriptografia de arquivos protegidos.
- Execução paralela CPU-bound.
- SIMD e benchmarks do motor.

## Próximas etapas
1. Especificar formatos e critérios de sucesso dos experimentos offline.
2. Projetar e testar gerador e traversal sem I/O.
3. Adicionar verificador criptográfico com bibliotecas mantidas e vetores de teste.
4. Adicionar worker pool, cancelamento e distribuição determinística.
5. Criar benchmarks reproduzíveis antes de otimizações específicas de CPU.
6. Documentar limites de uso, desempenho e compatibilidade.

## Decisões
- Rust pela segurança de memória e ownership explícito.
- Parser próprio para manter pequena a superfície de dependências.
- unsafe proibido no código da aplicação.
- Nenhuma promessa de desempenho superior ao C sem benchmark real.
