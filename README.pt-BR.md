# capitu

Põe um arquivo inteiro em uma página impressa ou em uma tela e o recupera de uma foto de celular.

O nome vem da Capitu de *Dom Casmurro*, de Machado de Assis, o primeiro livro que ele guardou.

*[English](README.md)*

```console
$ capitu write dom-casmurro.txt --protection 35
dom-casmurro.txt: 389.5 KB on 1 page
saved dom-casmurro.txt.pdf

$ capitu read photo.jpg
photo.jpg: page 1 of 1, about 1.2% of the cells read wrong
saved dom-casmurro.txt: 389.5 KB, checksum right
```

(Esta foto é a simulação de uma página impressa.)

A página é uma grade de células pretas e brancas. Um arquivo que não cabe em uma página continua na próxima. O que volta é o mesmo
arquivo, byte por byte, ou um erro: cada página e o arquivo inteiro têm um código de conferência.

## Situação

| Teste | Resultado |
|---|---|
| Romance de 389.465 bytes em uma tela de 1920 × 1080, cinco fotos na mão (Galaxy S24+, monitor curvo) | recuperado de cada uma das 5 fotos, com 2,5% a 6,4% das células lidas errado |
| O mesmo romance em uma página A4, células de 0,17 mm e de 0,13 mm | **só impressão e foto simuladas** |
| Página impressa em papel de verdade | ainda não testado |

Cada foto foi lida sozinha, sem mudar o programa depois de tiradas as fotos. Um desenho anterior da página também foi recuperado de
cada uma de quatro fotos; o programa mudou uma vez depois da primeira olhada nelas, para acompanhar a curva do monitor.

## Uso

Baixe o programa para Windows, Linux ou macOS nas [versões](https://github.com/LeonardoPizzoquero/capitu/releases) ou compile com o Rust 1.88 ou mais novo:

```sh
cargo install --git https://github.com/LeonardoPizzoquero/capitu
```

```sh
capitu write ARQUIVO                      # ARQUIVO.pdf, A4, células de 4 pontos a 600 dpi
capitu write ARQUIVO --dots 5             # células maiores: mais fácil de ler, cabe menos
capitu write ARQUIVO --screen 1920x1080   # ARQUIVO.png para uma tela
capitu read FOTO...                       # JPEG ou PNG, em qualquer ordem
```

Imprima em 100%, sem "ajustar à página". Fotografe de cima, com as quatro marcas dos cantos na imagem, e envie o arquivo original:
aplicativos de mensagem reduzem a foto. Várias fotos da mesma página se ajudam.

## Quanto cabe

Uma página A4 a 600 dpi, depois da compressão, com 35% da página reservados para consertos:

| Célula | Bytes por página |
|---|---|
| 0,13 mm (`--dots 3`) | 222.389 |
| 0,17 mm (`--dots 4`, padrão) | 123.735 |
| 0,21 mm (`--dots 5`) | 78.620 |
| 0,25 mm (`--dots 6`) | 50.165 |

Texto comprime para cerca de um quarto: o romance acima ocupa 106.818 bytes.

## Como funciona

1. O arquivo é comprimido com PPMd, forte em texto.
2. Um código corretor (repeat-accumulate irregular) espalha a proteção pela página toda: uma mancha custa um pouco em cada parte, em
   vez de tudo em um lugar.
3. Para ler, o programa acha as marcas dos cantos e a etiqueta ao lado delas e caminha de um bloco conhecido ao próximo. Por isso a
   página pode estar curva.
4. A câmera mistura cada célula com as vizinhas. Os blocos conhecidos ensinam a separá-las, em cada parte da página.
5. O conserto usa o quanto se tem certeza de cada célula, não só zeros e uns.

## Limites

- Fotos HEIC não são lidas; salve como JPEG.
- As quatro marcas dos cantos precisam aparecer.
- Não há criptografia: quem tem a página e este programa lê o arquivo.
- Antes de confiar em uma página impressa, leia-a uma vez.

## Trabalhos relacionados

[paper-optical-backup](https://github.com/CorvinYu/paper-optical-backup) usa QR codes e funciona com celular;
[paperback.rs](https://github.com/J0s3f/paperback.rs) e [optar](https://github.com/mezinster/optar) são feitos para scanner.

Licença MIT.
