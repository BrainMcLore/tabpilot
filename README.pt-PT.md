# TabPilot

[English](README.md) · [Українська](README.uk.md) · **Português (Portugal)** · [Русский](README.ru.md)

Envie uma ligação do telemóvel para o Brave ou o Chrome no PC com Windows. O vídeo é reproduzido no computador e o telemóvel funciona como comando. Só precisa de um navegador no telemóvel.

**[Transferir TabPilot.exe](https://github.com/BrainMcLore/tabpilot/releases/latest/download/TabPilot.exe)** · Windows x64 · [SHA-256](https://github.com/BrainMcLore/tabpilot/releases/latest/download/SHA256SUMS.txt)

<img align="right" width="270" src="docs/remote-pt-PT.png" alt="TabPilot · Português (Portugal)">

## Como ligar

1. Execute o ficheiro `TabPilot.exe` no PC. Deixe a consola aberta e escolha o Brave ou o Chrome na página de ligação.
2. Ligue o telemóvel à mesma rede Wi-Fi e leia o código QR. Também pode introduzir o endereço e os seis dígitos apresentados no PC.
3. Cole uma ligação, toque em **Abrir** e depois no botão de reprodução.

Para mudar de idioma, toque no globo no topo da página. O idioma inicial é o inglês. Cada dispositivo guarda a sua escolha.

## Durante a reprodução

- Avance ou recue 10 segundos ou toque na linha de tempo. Ajuste o volume e a velocidade.
- **Ecrã inteiro** expande o vídeo no PC. Volte a tocar para sair do modo de ecrã inteiro.
- **Qualidade** e **Áudio** mostram as opções disponíveis no leitor ou na página. Uma marca indica a opção atual quando o site a disponibiliza. Se faltar uma opção, use **Pré-visualizar separador** para abrir o menu do site.
- **Ignorar anúncio** fica realçado quando o site disponibiliza o botão. O TabPilot só clica quando o utilizador pede.
- Em **Pré-visualizar separador**, toque na imagem para clicar na página, desloque a página ou escreva no campo selecionado. Use o botão dos separadores para mudar de separador ou fechá-lo.

Depois de mudar de faixa de áudio, toque novamente em **Qualidade**. O TabPilot pode abrir as definições do leitor e consultar o submenu de qualidade. Se a lista estiver incompleta, abra **Pré-visualizar separador**, toque em **Ampliar** e depois na roda dentada do leitor. Toque em **Qualidade** por baixo da imagem para repetir a pesquisa ou escolha a resolução na própria imagem.

<br clear="right">

## Atualizações automáticas

Se tiver a versão 1.0.0, transfira o novo EXE uma vez e substitua o anterior com o TabPilot fechado. A partir da versão 1.1.0, a aplicação consulta o GitHub ao iniciar e a cada seis horas. Transfere a nova versão estável, compara o SHA‑256 com o valor do GitHub e com `SHA256SUMS.txt` e substitui o EXE. É necessária permissão de escrita na pasta. A versão anterior fica na mesma pasta com o sufixo `.tabpilot-previous`.

Pode terminar de ver o vídeo. Clique em **Reiniciar** no PC ou abra a aplicação mais tarde. A janela de reprodução fecha-se ao reiniciar e terá de voltar a ligar o telemóvel. Para desativar as verificações, feche o TabPilot e adicione a linha `updates=off` a `%LOCALAPPDATA%\TabPilot\settings.txt`. Crie o ficheiro se necessário.

## Acesso e rede

Qualquer pessoa com o código ou a ligação do código QR pode ver e controlar os separadores do perfil separado do TabPilot. Utilize uma rede doméstica de confiança. O HTTP local transmite texto e imagens sem encriptação. Evite introduzir palavras-passe pelo comando e não exponha a porta 8787 à Internet.

**Alterar o código e desligar os comandos** invalida a chave anterior. **Parar** fecha a janela de reprodução e o servidor. Volte a executar o programa para reabrir a página de ligação. O histórico e os cookies ficam em `%LOCALAPPDATA%\TabPilot`.

## Resolução de problemas

O ficheiro não tem assinatura digital e o Windows poderá mostrar um aviso. Verifique a firewall e confirme que os dois dispositivos estão na mesma sub-rede. Uma rede de convidados pode impedir a comunicação entre dispositivos.

Alguns sites exigem um primeiro clique no vídeo. Toque na imagem do separador. Os conteúdos protegidos, as transmissões em direto e alguns leitores podem limitar a captura, o avanço ou o modo de ecrã inteiro.

Testado no Brave e no Chrome for Testing em Windows, com um vídeo local e um ecrã de telemóvel emulado. Não foi testado em telemóveis físicos nem em serviços de streaming específicos.

[Compilação, testes e licenças](README.md#build-and-test)
