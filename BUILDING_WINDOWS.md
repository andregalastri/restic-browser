# Compilar este fork no Windows

A compilação é necessária em apenas um computador. Depois, distribua o
executável resultante para as demais estações.

## Preparação

Instale os requisitos da [documentação do Tauri para Windows](https://tauri.app/start/prerequisites/#windows):

- Node.js LTS com npm.
- Rust estável, usando o destino MSVC padrão do instalador do Windows.
- Visual Studio Build Tools, com a carga **Desenvolvimento para desktop com C++**
  e um Windows SDK. O editor completo do Visual Studio é opcional.
- WebView2 Runtime. Se o Restic Browser original abre nesse computador, esse
  requisito já está atendido.

Depois de instalar os requisitos, abra um novo PowerShell.

## Clonar a versão com as alterações (uma única vez)

Instale também o Git para Windows se o comando `git --version` não estiver
disponível. A pasta extraída de um ZIP não contém o histórico Git; para começar
a usar Git, clone em uma pasta nova.

As alterações estão na branch `fix/recovery-copies`, no pull request #1.
A branch `master` permanece na versão original até a integração desse PR.

```powershell
git clone --branch fix/recovery-copies https://github.com/andregalastri/restic-browser.git "D:\Programação\Restic-Browser-Git"
cd "D:\Programação\Restic-Browser-Git"
git branch --show-current
```

O último comando deve mostrar `fix/recovery-copies`. O clone já configura
essa branch para acompanhar a correspondente no GitHub. Esse procedimento é
feito uma vez; as próximas atualizações são recebidas com `git pull`.

Ajuste apenas a pasta de destino se quiser usar outro local.

## Verificar e compilar

```powershell
npm ci
npm run test:recovery
npm run test:preferences
npm run tauri build -- --no-bundle
```

O executável fica em:

```text
src-tauri\target\release\Restic-Browser.exe
```

O aplicativo continua precisando do `restic.exe` (versão 0.16.0 ou superior).
Você pode indicar o arquivo no primeiro uso ou iniciar assim:

```powershell
.\Restic-Browser.exe --restic C:\Restic\restic.exe
```

## Teste completo com Restic

Além dos testes de nomes, caminhos e conflitos, há um teste que cria seu próprio
repositório temporário, faz backup, altera o original e recupera arquivos e uma
pasta. Esse teste não utiliza o repositório do escritório.

```powershell
$env:RESTIC_TEST_BINARY = 'C:\Restic\restic.exe'
npm run test:recovery -- -- --include-ignored
```

Antes de distribuir, teste também os botões na interface com o repositório de
teste: escolha uma versão, recupere em outra pasta e na pasta original, repita
a operação e confira a criação da cópia numerada.

## Receber as próximas atualizações

Na pasta clonada, execute:

```powershell
cd "D:\Programação\Restic-Browser-Git"
git pull --ff-only
npm ci
npm run test:recovery
npm run test:preferences
npm run tauri build -- --no-bundle
```

Isso atualiza a branch `fix/recovery-copies` já selecionada e recompila o
executável. Não é necessário baixar outro ZIP ou clonar novamente.

Quando o PR for integrado à `master`, será possível trocar para ela com
`git switch master` e continuar usando `git pull --ff-only` normalmente.
