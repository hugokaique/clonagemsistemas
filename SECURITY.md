# Política de segurança

## Versões suportadas

Apenas a versão mais recente do CloneForge recebe correções de segurança. Antes de relatar um problema, verifique se ele também ocorre na última versão publicada.

## Como reportar uma vulnerabilidade

Não abra issues públicas para vulnerabilidades de segurança.

Relate o problema de forma privada pelo botão **"Report a vulnerability"**, na aba **Security** do repositório no GitHub. Esse canal mantém os detalhes restritos aos mantenedores até que a correção seja publicada.

Inclua, na medida do possível:

- sistema operacional e versão (por exemplo, Windows 11, macOS 14 ou Ubuntu 24.04);
- versão do CloneForge utilizada;
- passos detalhados para reproduzir o problema;
- impacto esperado, por exemplo: escrita no disco errado, contorno da proteção do disco do sistema ou elevação de privilégios.

Não envie números de série de discos, dados pessoais nem arquivos de imagem de disco com conteúdo sensível.

## Prioridade

O CloneForge escreve diretamente em discos brutos com privilégios de administrador ou root. Por isso, têm prioridade máxima os problemas que possam:

- fazer o aplicativo gravar dados no disco errado;
- contornar a proteção que impede a escrita no disco do sistema;
- escalar privilégios pelo helper do Linux (`cloneforge-helper`, executado via `pkexec`), por exemplo fazendo-o ler ou gravar arquivos que o usuário que o chamou não poderia acessar.

## Modelo de ameaça resumido

- **Windows:** o app inteiro roda como Administrador (UAC na abertura). A proteção do disco do sistema é aplicada no backend, independentemente da interface.
- **Linux:** a interface roda sem privilégio. Só o `cloneforge-helper` roda como root, via `pkexec`. Como a autorização do Polkit fica em cache por alguns minutos (`auth_admin_keep`), qualquer processo do mesmo usuário pode chamar o helper nesse intervalo; por isso o helper refaz todas as validações e nunca confia no que vem da interface. Quando roda como root, ele só lê e grava **dispositivos** presentes na própria enumeração, e abre os **arquivos** de imagem com a identidade de quem chamou o `pkexec`.
- **macOS:** ainda não há elevação automática; as operações em disco exigem executar o app como root.
