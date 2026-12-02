# Changelog

Todas as mudanças relevantes do CloneForge são registradas aqui.
O formato segue o [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e o projeto usa [versionamento semântico](https://semver.org/lang/pt-BR/).

## [Não lançado]

A v0.1.0 tem falhas que podem apagar o disco errado ou corromper restaurações. Atualize assim que esta versão for publicada.

### Segurança
- **Proteção do disco do sistema fail-closed.** O destino só é aceito se for um disco físico presente na enumeração, e nunca o disco do sistema — em qualquer grafia de caminho (`\\.\physicaldrive0`, `//./…`, `\\?\…`), symlink ou partição. Se a enumeração falhar, a operação é abortada (antes a proteção era simplesmente pulada).
- **Linux:** o disco da raiz é reconhecido também com LVM, LUKS, RAID e ZFS; a mídia de boot de um sistema live, o `/home` e o swap ativo contam como disco do sistema; raiz num dispositivo que não bate com nenhum disco vira erro.
- **macOS:** o disco físico por trás do container APFS de boot é marcado como disco do sistema.
- **Helper do Linux (`cloneforge-helper`, root via `pkexec`):** refaz todas as validações; como root, só lê e grava discos e partições da própria enumeração e abre os arquivos de imagem com a identidade de quem chamou o `pkexec`. Antes, qualquer processo do usuário podia usá-lo, na janela em que o Polkit guarda a senha, para ler ou gravar qualquer arquivo do sistema.
- O filesystem do partclone vem de uma lista fechada (antes o campo virava nome de executável rodado como root).
- O volume passado ao snapshot VSS é validado antes de entrar no script PowerShell (injeção de comando como Administrador).
- Imagens e clones em arquivo são criados com permissão `0600` no Linux/macOS: contêm o disco inteiro, inclusive arquivos que outros usuários não podem ler.
- Content Security Policy ativada; o plugin `shell` (não usado) foi removido.

### Corrigido
- Restaurar imagem Smart Copy do Windows sempre falhava ("o header declara N bytes"): o header agora guarda o tamanho real. Imagens da v0.1.0 continuam restauráveis.
- Imagem Smart Copy do Linux (partclone) era gravada crua no disco no restore; agora passa pelo `partclone.restore`. Imagens `.dmg` do macOS passam pelo `asr`.
- Imagem corrompida era restaurada e reportada como sucesso quando "verificar" estava desmarcado; a integridade da imagem agora é sempre conferida.
- O erro de gravação do último bloco de uma clonagem era perdido; um clone truncado sem verificação aparecia como sucesso.
- Escritas em disco bruto não eram alinhadas ao setor e os volumes montados no destino não eram liberados; agora os volumes são travados/desmontados antes (Windows, Linux e macOS).
- Smart Copy em FAT/exFAT no Windows gerava imagem corrompida sem aviso; agora só NTFS/ReFS são aceitos.
- Criar imagem destruía o backup anterior em caso de falha: a escrita vai para `.part` e só substitui o arquivo quando completa.
- "Origem = destino" era decidido pelo texto do caminho; o mesmo arquivo por symlink, junction ou `/private/var` passava.
- Os pacotes `.deb`/`.rpm` não incluíam o helper nem a policy do Polkit: nenhuma operação de disco funcionava no Linux instalado.
- `bootstrap.sh` abortava no Ubuntu/Debian (pacote `sfdisk` inexistente).
- Velocidade e ETA da verificação usavam o cronômetro da cópia; o histórico gravava a hora do fim como início; o helper saía com código 0 em erro.

### Adicionado
- Cancelamento de qualquer operação (inclusive pelo helper do Linux); uma operação por vez; fechar a janela é bloqueado durante uma gravação.
- Confirmação em modal próprio com origem, destino, partições e caixa de ciência — Enter não confirma.
- A lista de discos se atualiza ao voltar para a janela; diálogos nativos para escolher a saída da imagem e para abrir uma imagem fora do catálogo.
- Histórico com tipo da operação, duração e status (`cancelado`, `interrompido`); log em arquivo (`cloneforge.log`).
- Compressão zstd em várias threads com checksum no frame; header `.cfimg` com tipo e descrição da origem e data de criação.
- Motor separado em `cloneforge-core`, sem dependência de GUI (o helper root não carrega a pilha gráfica).
- CI em Linux, macOS e Windows (clippy, testes, E2E do helper, testes como root no Linux, conferência do `.deb`); auditoria semanal de dependências; Dependabot.
- Release em rascunho com `SHA256SUMS.txt` e conferência da tag contra a versão dos manifestos.
- `SECURITY.md`, modelos de issue e este changelog.

### Limitações conhecidas
- macOS: ainda não há elevação automática; operações em disco exigem executar o app como root.
- Restaurar imagem de partição grava no início de um disco inteiro (não numa partição).
- Nenhuma gravação em disco físico foi testada nesta versão; o roteiro está em `TESTES_ACEITACAO.md`.

## [0.1.0] — 2026-10-26

Primeira versão publicada.
