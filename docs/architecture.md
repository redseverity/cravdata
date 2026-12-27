# Arquitetura

## Princípios
- Parsing, configuração, validação e apresentação separados.
- Estado explícito, sem configuração global mutável.
- Result para falhas e Option para valores opcionais.
- Ownership padrão do Rust; unsafe proibido.
- Sem dependências externas enquanto a superfície funcional for pequena.

## Fluxo
argv → cli::parse → CliAction → Settings::validate → ui::settings.

O parser retorna Help sem exigir configuração obrigatória, ou Run com Settings validada posteriormente.

## Módulos
- cli: modo, flags e argumentos posicionais.
- config: Settings, HashSettings, FileSettings e invariantes.
- ui: ajuda e painel de configuração.
- main: fronteira do processo, códigos de saída e orquestração.

## Limite funcional
A revisão C não possuía implementação de engine/core: o fluxo terminava após validar e, opcionalmente, imprimir configurações. Esta migração não inventa geração de candidatos, cracking de hashes, descriptografia ou paralelismo.

## Evolução
Manter futuro motor independente da CLI. Especificar e testar gerador, espaço de busca, verificador e cancelamento antes de otimizações SIMD ou código unsafe.
