# Models

All of them run on the processor with [rten](https://github.com/robertknight/rten) (`crates/backend/src/files/model.rs`), only while a pet works on a file.

## `u2netp.onnx`

Finds the subject of a picture, for removing its background (`crates/backend/src/files/cutout.rs`).

- Source: the small variant of [U-2-Net](https://github.com/xuebinqin/U-2-Net) by Xuebin Qin and others, Apache License 2.0, as published by [rembg](https://github.com/danielgatis/rembg/releases/tag/v0.0.0) (SHA-256 `309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8`).
- Changes: the weights are 16-bit floats, which a `Cast` turns back into 32-bit ones; the picture may have any size; only the first of the seven outputs is left. 8-bit weights lose thin parts.
- SHA-256: `073bfe7b24e244c3f78657a0c8c77ec33a5fc32c0aefe47a7d6d37ea65d8ee99`

## `lines.onnx`

Finds the lines of words on a photo at any angle (`crates/backend/src/files/lines.rs`), since the text recognition of Windows misses many of them on signs.

- Source: [PP-OCRv6_tiny_det_onnx](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx/tree/2ba1506c0380b8f0b03dd142459aac66d4421f6c) by the PaddleOCR team, Apache License 2.0 (SHA-256 `193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8`).
- Changes: the weights are 8-bit integers, one scale for each output of a layer, which a `Cast` and a `Mul` turn back into floats; it takes one picture at a time. The input is blue, green and red; the output says for each place how likely words are there.
- SHA-256: `d32d25c58805d2d2998edd30730d138c9c849634202040a35feb5da9df3cef67`

## `vietnamese.onnx` and `vietnamese.txt`

Reads one line of Vietnamese (`crates/backend/src/files/letters.rs`), since the text recognition of Windows does not know the language.

- Source: `script/Vietnamese.traineddata` of [tessdata_best](https://github.com/tesseract-ocr/tessdata_best) by the Tesseract authors, Apache License 2.0 (SHA-256 `763c04c791888e912efa4a23b55f795baf371bd953697535b1dc9935045c8fd5`).
- Changes: the network is written as ONNX with the same weights in 8 bits, one scale for each row, which a `Cast` and a `Mul` turn back into floats. The input is a line 48 pixels high, from -1 for ink to 1 for paper; the output says for each step how likely each letter is.
- `vietnamese.txt` holds the letters in the order of the output on its first line, separated by tabs (the empty one stands for nothing new), then the words of the same file, sorted by their bytes.
- SHA-256: `0a7917da197bea1310db818ca99cd5c8547b6dc2353826618b990d85024d1353` and `35e3bba2b967181c609558bb054b42a11c9b84fc23793c57b325f9bdcce3f732`
