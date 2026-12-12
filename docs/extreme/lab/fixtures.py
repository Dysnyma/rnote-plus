"""Generate reproducible drawing and PDF fixtures without reading user documents."""
import argparse
import gzip
import hashlib
from pathlib import Path
import random
import zlib


def drawing(path, count, dense):
    spacing_x, spacing_y, dx, dy = (5, 5, 1, 1) if dense else (80, 50, 4, 2)
    columns = 100
    rows = min((count + columns - 1) // columns, 100) if dense else (count + columns - 1) // columns
    width, height = columns * spacing_x + 44, max(420, rows * spacing_y + 20)
    with path.open('xb') as output, gzip.GzipFile(filename='', fileobj=output, mode='wb', mtime=0) as file:
        file.write((f'<xournal fileversion="4"><title>Rnote rendering lab</title>'
                    f'<page width="{width}" height="{height}">'
                    '<background type="solid" color="#ffffffff" style="plain"/><layer>').encode())
        widths = ' '.join(str((j + 2) / 4) for j in range(9))
        for i in range(count):
            x, y = i % columns * spacing_x + 6, (i // columns % rows) * spacing_y + 6
            coordinates = ' '.join(f'{x+j*dx} {y+((i+j)%5)*dy}' for j in range(9))
            file.write(f'<stroke tool="pen" color="black" width="{widths}">{coordinates}</stroke>\n'.encode())
        file.write(b'</layer></page></xournal>')


def pdf(path, pages):
    offsets = [0]
    rng = random.Random(551813)

    def obj(file, data):
        number = len(offsets)
        offsets.append(file.tell())
        file.write(f'{number} 0 obj\n'.encode() + data + b'\nendobj\n')

    def stream(data, attributes=''):
        payload = zlib.compress(data)
        return (f'<< /Length {len(payload)} /Filter /FlateDecode {attributes} >>\nstream\n'.encode()
                + payload + b'\nendstream')

    # Each page has a Page, a vector content stream and an image object, in that order.
    with path.open('xb') as file:
        file.write(b'%PDF-1.4\n%\xe2\xe3\xcf\xd3\n')
        kids = ' '.join(f'{4 + 3 * i} 0 R' for i in range(pages))
        obj(file, b'<< /Type /Catalog /Pages 2 0 R >>')
        obj(file, f'<< /Type /Pages /Count {pages} /Kids [{kids}] >>'.encode())
        obj(file, b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>')
        for i in range(pages):
            number = 4 + 3 * i
            rotate = 90 if i % 6 == 3 else 0
            width, height = (612, 792) if i % 2 == 0 else (595, 842)
            obj(file, (f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}]'
                       f' /CropBox [12 16 {width - 12} {height - 16}] /Rotate {rotate}'
                       f' /Resources << /Font << /F 3 0 R >> /XObject << /Im {number + 2} 0 R >> >>'
                       f' /Contents {number + 1} 0 R >>').encode())
            marks = '\n'.join(f'{36+(j%20)*24} {425+(j//20)*13} 16 8 re f' for j in range(480))
            content = (f'BT /F 15 Tf 36 764 Td (Synthetic page {i+1:03}) Tj ET\n'
                       'q 300 0 0 336 36 60 cm /Im Do Q\n'
                       f'0.18 0.28 0.43 rg\n{marks}').encode()
            obj(file, stream(content))
            obj(file, stream(rng.randbytes(192 * 224 * 3),
                             '/Type /XObject /Subtype /Image /Width 192 /Height 224 '
                             '/ColorSpace /DeviceRGB /BitsPerComponent 8'))
        xref = file.tell()
        file.write(f'xref\n0 {len(offsets)}\n0000000000 65535 f \n'.encode())
        for offset in offsets[1:]:
            file.write(f'{offset:010} 00000 n \n'.encode())
        file.write(f'trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n'.encode())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path, help='new directory for the generated fixtures')
    parser.add_argument('--strokes', nargs='+', type=int, default=[1000, 10000, 100000])
    parser.add_argument('--pdf-pages', type=int, default=240)
    parser.add_argument('--dense', action='store_true')
    options = parser.parse_args()
    if not all(n > 0 for n in options.strokes) or options.pdf_pages < 1:
        parser.error('stroke and page counts must be positive')
    options.output.mkdir(parents=True, exist_ok=False)
    density = 'dense' if options.dense else 'spread'
    for count in dict.fromkeys(options.strokes):
        drawing(options.output / f'{density}-{count}.xopp', count, options.dense)
    pdf(options.output / f'lab-{options.pdf_pages}p.pdf', options.pdf_pages)
    for path in sorted(options.output.iterdir()):
        with path.open('rb') as data:
            print(hashlib.file_digest(data, 'sha256').hexdigest(), path.name)


if __name__ == '__main__':
    main()
