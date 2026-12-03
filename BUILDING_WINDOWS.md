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

Depois de instalar os requisitos, abra um novo PowerShell na pasta do código
deste fork. Use a branch que contém a correção, indicada no pull request.

## Verificar e compilar

```powershell
npm ci
npm run test:recovery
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
