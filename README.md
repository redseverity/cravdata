# cravdata

Ferramenta Rust para benchmark de keyspace e experimentos criptográficos offline em ambientes próprios/autorizados.

## Recursos
- Benchmark paralelo e determinístico de espaço combinatório.
- Busca offline de candidatos para hashes de laboratório.
- Algoritmos: MD5, SHA-1, SHA-224, SHA-256, SHA-384 e SHA-512.
- Busca hash percorre todo o keyspace configurado por padrão, sem flag de unlimited.
- Checkpoint automático e retomada de progresso com `--checkpoint`.

## Build e testes
```bash
cargo build --release
cargo test
```

## Exemplo com retomada
```bash
./target/release/cravdata hash --algorithm sha256 --charset abc --min 1 --max 12 --threads 4 --checkpoint cravdata.state HASH_HEXADECIMAL
```

O arquivo de checkpoint é atualizado a cada 50.000 candidatos concluídos. Se o processo for encerrado, execute novamente o mesmo comando com o mesmo caminho de checkpoint. A retomada é automática. É possível alterar o número de threads e o limite de iterações; algoritmo, hash-alvo, charset e comprimentos precisam permanecer iguais. Quando o limite de iterações for atingido, o checkpoint é preservado para permitir aumentar o limite ou usar `--unlimited) na próxima execução. O checkpoint é removido ao encontrar correspondência ou concluir todo o espaço de busca.

## Opções
- `--algorithm`: md5, sha1, sha224, sha256, sha384, sha512.
- `--charset`: símbolos únicos que podem compor o candidato.
- `--min` / `--max`: tamanhos entre 1 e 10.000.
- `--threads`: workers paralelos (1–256).
- `--iterations`: máximo de iterações do benchmark; não limita a busca hash.
- `--checkpoint <path>`: salva e retoma o progresso automaticamente.

## Limitações e operação
- O espaço de busca ainda é calculado em `u128); espaços maiores são rejeitados.
- O checkpoint é gravado após cada bloco concluído (50.000 candidatos). Uma interrupção abrupta pode fazer repetir no máximo o bloco que estava em andamento.
- Use armazenamento local confiável. A durabilidade depende do sistema de arquivos e do dispositivo.
- Checkpoint não evita falhas de hardware, perda do disco ou corrupção física do armazenamento.
- Apenas hashes diretos sem salt ou parâmetros adicionais; bcrypt, scrypt, Argon2 e PBKDF2 não são suportados.
- `file` mode ainda não está implementado.

Use somente hashes de laboratório ou sistemas sob sua autorização.
