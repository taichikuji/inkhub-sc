#!/usr/bin/env python3
"""Create non-personal PDF/CBZ bench fixtures; requires reportlab and Poppler."""
from pathlib import Path
import subprocess
import zipfile
from reportlab.pdfgen import canvas

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'out/koreader/fixtures'
OUT.mkdir(parents=True,exist_ok=True)
pdf=OUT/'InkHub KOReader test.pdf'
doc=canvas.Canvas(str(pdf),pagesize=(600,800),invariant=1)
doc.setTitle('InkHub KOReader test')
for page in range(1,5):
    doc.setFillGray(0)
    doc.setFont('Helvetica-Bold',26)
    doc.drawString(48,738,f'InkHub reader test / {page}')
    doc.setFont('Helvetica',15)
    doc.drawString(48,695,'PDF text, greyscale and page-position test.')
    doc.drawString(48,665,'Turn a page. Sleep and wake. Exit and reopen.')
    for index in range(16):
        doc.setFillGray(index/15)
        doc.rect(48+index*31,545,31,72,fill=1,stroke=0)
    doc.setStrokeGray(0)
    doc.rect(48,545,496,72,fill=0,stroke=1)
    doc.setFillGray(0)
    doc.setFont('Helvetica',14)
    doc.drawString(48,515,'Sixteen levels from black to white')
    if page%2:
        doc.rect(48,150,240,280,fill=1,stroke=0)
        doc.setFillGray(1)
        doc.setFont('Helvetica-Bold',72)
        doc.drawCentredString(168,265,str(page))
    else:
        doc.setFont('Helvetica',15)
        doc.drawString(48,405,'This area is deliberately empty.')
        doc.drawString(48,375,'A full refresh should clear the previous block.')
    doc.setFillGray(0)
    doc.setFont('Helvetica',12)
    doc.drawRightString(552,45,f'Page {page} of 4')
    doc.showPage()
doc.save()
subprocess.run(['pdftoppm','-r','120','-png',str(pdf),str(OUT/'page')],check=True)
with zipfile.ZipFile(OUT/'InkHub KOReader comic.cbz','w',zipfile.ZIP_DEFLATED) as comic:
    for page in sorted(OUT.glob('page-*.png')):
        comic.write(page,page.name)
print(OUT)
