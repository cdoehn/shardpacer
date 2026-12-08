"""Erzeugt die lokalen Leseansichten aus einem SpecRoad-Dokument- und einem Planexport."""
import argparse
from collections import defaultdict
from hashlib import sha256
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import tarfile
import xml.etree.ElementTree as ET


def node(parent, tag, text=None, **attrs):
    result = ET.SubElement(parent, tag, attrs)
    result.text = text
    return result


def link(parent, text, target):
    return node(parent, 'a', text, href=target)


def short_anchor(label):
    return label.lower().replace('.', '-')


def native_anchor(identifier):
    return 'artifact-' + identifier.encode().hex()


def links(parent, items):
    for index, (label, target) in enumerate(items):
        a = link(parent, label, target)
        if index + 1 < len(items):
            a.tail = ' · '


class Page(HTMLParser):
    void = {'area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr'}

    def __init__(self, content):
        super().__init__(convert_charrefs=True)
        self.tree = ET.TreeBuilder()
        self.feed(content)
        self.close()
        self.root = self.tree.close()

    def handle_starttag(self, tag, attrs):
        self.tree.start(tag, {k: v or '' for k, v in attrs})
        if tag in self.void:
            self.tree.end(tag)

    def handle_endtag(self, tag):
        if tag not in self.void:
            self.tree.end(tag)

    def handle_data(self, data):
        self.tree.data(data)


# Alle Ressourcen bleiben lokal. Der native Export liefert die CSP und den fachlichen Inhalt.
STYLE = """
:root{color-scheme:light;--text:#182831;--sub:#485e68;--link:#07585b;--line:#cbd8d9;--paper:#fff}
*{box-sizing:border-box}html{scroll-padding-top:1.2rem}body{max-width:none;margin:0;padding:0;background:#f5f8f7;color:var(--text);font:1rem/1.58 system-ui,sans-serif}
.frame{max-width:84rem;margin:auto;padding:2rem clamp(1rem,3vw,3rem) 4rem}.layout{display:grid;grid-template-columns:minmax(12rem,17rem) minmax(0,1fr);gap:clamp(1.2rem,4vw,4rem);align-items:start}
nav{position:sticky;top:1rem;max-height:92vh;overflow:auto;padding-right:.8rem}nav ol,nav ul{padding-left:1.3rem}nav li{margin:.48rem 0}main{min-width:0;background:var(--paper);border:1px solid var(--line);border-radius:.5rem;padding:clamp(1rem,3vw,2.4rem)}
h1,h2,h3,h4,h5,h6{line-height:1.25;color:#162e35}h1{font-size:clamp(1.8rem,4vw,2.7rem);margin:.2em 0 .45em}h2{font-size:1.55rem;padding-top:1em}h3{font-size:1.25rem}h4,h5,h6{font-size:1.08rem}
a{color:var(--link);text-underline-offset:.18em}a:focus-visible,summary:focus-visible{outline:3px solid #cb8000;outline-offset:3px}
p,li{overflow-wrap:anywhere}p{white-space:normal}li{margin:.28rem 0}.requirement{margin:.85rem 0;padding:.1rem 1rem .7rem;border-left:.23rem solid #257371;background:#f4f8f7}
.requirement h3,.requirement h4,.requirement h5,.requirement h6{margin:.65rem 0 .35rem}.requirement p{margin:.3rem 0}.key{font-family:ui-monospace,monospace;font-size:.88em;font-weight:650;white-space:nowrap}.trace,.meta,.state{font-size:.88rem;color:var(--sub)}
nav h2{padding:0;font-size:1.05rem}summary{cursor:pointer;font-weight:650}table{border-collapse:collapse;display:block;max-width:100%;overflow:auto}td,th{border:1px solid var(--line);padding:.38rem .55rem;vertical-align:top}
pre{overflow:auto;white-space:pre;background:#f2f5f6;padding:1rem;border-radius:.3rem}code{font:0.91em ui-monospace,monospace}footer{margin-top:2rem;color:var(--sub)}
.skip{position:absolute;left:-10000px}.skip:focus{position:static}.phase{padding:0 0 .5rem}.state{margin-left:.5rem}.testcase:target,.requirement:target,:target+h2,:target+h3{outline:2px solid #c88122;outline-offset:3px}
@media(max-width:52rem){.layout{display:block}nav{position:static;max-height:none;padding:0 0 .8rem}nav details:not([open]){margin-bottom:.5rem}.frame{padding-top:1rem}main{padding:1rem}}
@media print{body{background:white;color:black}.layout{display:block}nav,.skip{display:none}.frame,main{padding:0;border:0}h2,h3,h4{break-after:avoid}.requirement{break-inside:avoid}a{color:inherit}}
"""


def layout(root, title, lead):
    root.set('lang', 'de')
    head = root.find('head')
    node(head, 'meta', name='viewport', content='width=device-width,initial-scale=1')
    node(head, 'style', STYLE)
    body = root.find('body')
    body.clear()
    link(body, 'Zum Inhalt', '#inhalt').set('class', 'skip')
    frame = node(body, 'div', **{'class': 'frame'})
    header = node(frame, 'header')
    node(header, 'h1', title)
    node(header, 'p', lead, **{'class': 'meta'})
    columns = node(frame, 'div', **{'class': 'layout'})
    nav = node(columns, 'nav', **{'aria-label': 'Inhaltsverzeichnis'})
    content = node(columns, 'main', id='inhalt')
    return nav, content, node(frame, 'footer')


def add_key_links(parent, known):
    pattern = re.compile(r'(?<![\w-])SP-\d{2}(?:\.\d{2})?(?![\w.-])|(?<![\w-])SP-\d{2}(?:\.\d{2})?(?=\.(?:\s|$))')
    def split(element, child, value):
        if not value:
            return
        matches = [m for m in pattern.finditer(value) if m[0] in known]
        if not matches:
            return
        index = 0 if child is None else list(element).index(child)+1
        if child is None:
            element.text = value[:matches[0].start()]
        else:
            child.tail = value[:matches[0].start()]
        for n, match in enumerate(matches):
            key = match[0]
            a = ET.Element('a', {'class':'key','href':'#'+short_anchor(key)})
            a.text = key
            a.tail = value[match.end():matches[n+1].start() if n+1<len(matches) else len(value)]
            element.insert(index+n, a)
    for element in reversed(list(parent.iter())):
        if element.tag in ('a','pre','code','style'):
            continue
        children = list(element)
        split(element, None, element.text)
        for child in children:
            split(element, child, child.tail)


def document_view(root, records, plan):
    reqs = {k:v for k,v in records.items() if v['artifact_type']=='requirement'}
    tests = {k:v for k,v in records.items() if v['artifact_type']=='test'}
    steps = defaultdict(list)
    for row in plan['records']:
        if row.get('entry_kind')=='step':
            for binding in row['requirement_bindings']:
                steps[binding['requirement_id']].append(row['display_id'])
    lookup = {native_anchor(k):v for k,v in records.items()}
    blocks = list(root.find('body'))
    nav, main, foot = layout(root, 'ShardPacer – Spezifikation', f'{len(reqs)} Anforderungen · {len(tests)} geplante Abnahmekriterien')
    node(nav, 'h2', 'Inhalt')
    menu = node(nav, 'ol')
    sep = node(nav, 'p')
    link(sep, 'W/R/C-Implementierungsplan', 'ShardPacer-Implementierungsplan.html')
    meta = node(foot, 'details')
    node(meta,'summary','SpecRoad-Exportdaten')
    known = {r['display_id'] for r in reqs.values()}
    cases_seen = set()
    for index, block in enumerate(blocks):
        if block.tag=='p':
            # SpecRoad emits an empty query as an anchor followed by a standalone paragraph.
            preceding = lookup.get(blocks[index - 1].get('id'), {}) if index else {}
            if block.text == 'No matching artifacts.' and preceding.get('title') == 'Offene Entscheidungsfragen aus dem Issue-Register':
                block.text = 'Keine offenen Implementierungsentscheidungen.'
                main.append(block)
            else:
                meta.append(block)
            continue
        marker = next((a for a in block.iter('a') if a.get('id') in lookup),None)
        r = lookup[marker.get('id')] if marker is not None else None
        if r and r['artifact_type']=='document':
            main.append(marker)
            continue
        main.append(block)
        if not r:
            continue
        typ = r['artifact_type']
        if typ=='section' and block.find('h2') is not None:
            link(node(menu,'li'), r['title'], '#'+native_anchor(r['id']))
        elif typ=='content_block' and r.get('title')=='Text · Akzeptanzkriterien und Testszenarien':
            for ordered in block.iter('ol'):
                for idx,li in enumerate(ordered.findall('li'),int(ordered.get('start','1'))):
                    d=f'AK-{idx:02}'
                    assert d not in cases_seen
                    cases_seen.add(d)
                    li.set('id',short_anchor(d));li.set('class','testcase')
        elif typ=='requirement':
            label=r['display_id']; block.set('id',short_anchor(label));block.set('class','requirement')
            heading=next(c for c in block if re.fullmatch('h[1-6]',c.tag))
            heading.text=label+' · '+r['title']
            for p in list(block.findall('p')):
                if p.text and p.text.startswith(('artifact_type:', 'revision:')):
                    block.remove(p)
                elif p.text and p.text.startswith('normative_force:'):
                    p.text=p.text.split(':',1)[1].strip()
                    p.set('class','meta')
            evidence=[tests[e['target']]['display_id'] for e in r['relations'] if e['type']=='verified_by']
            trace=node(block,'p', **{'class':'trace'})
            trace.text='Abnahme '
            links(trace,[(k,'#'+short_anchor(k)) for k in sorted(evidence)])
            step_links=node(block,'p', **{'class':'trace'});step_links.text='Umsetzung '
            links(step_links,[(s,'ShardPacer-Implementierungsplan.html#schritt-'+s) for s in steps[r['id']]])
            for decision in records.values():
                if decision['artifact_type']=='decision' and any(e['type']=='constrains' and e['target']==r['id'] for e in decision['relations']):
                    audit=node(block,'p', **{'class':'trace'})
                    audit.text='Entscheidung '
                    link(audit,decision['display_id'],'../spec/decisions/'+decision['id']+'.json')
            continue
        if typ=='content_block' and r.get('block_kind')=='query':
            issue_by_id={v['id']:v for v in records.values() if v['artifact_type']=='issue'}
            for table in block.iter('table'):
                rows=table.findall('./tbody/tr')
                if rows and all(''.join(row[0].itertext()) in issue_by_id for row in rows):
                    headings=table.find('./thead/tr')
                    headings.remove(headings[0])
                    for row in rows:
                        issue=issue_by_id[''.join(row[0].itertext())]
                        row.remove(row[0])
                        row[0].clear()
                        link(row[0],issue['display_id'],'../spec/issues/'+issue['id']+'.json')
        add_key_links(block,known)
    assert cases_seen=={r['display_id'] for r in tests.values()}
    return root


def plan_view(records, data):
    root=ET.Element('html');head=node(root,'head');node(head,'meta',charset='utf-8')
    node(head,'meta',**{'http-equiv':'Content-Security-Policy','content':"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"})
    node(head,'meta',name='specroad-plan-id',content=data['plan_id'])
    node(head,'meta',name='specroad-plan-sha256',content=data['source_sha256'])
    title=data['records'][0]['title'];node(head,'title',title);node(root,'body')
    byid={r['id']:r for r in data['records']}
    children=[r for r in byid.values() if r.get('entry_kind')=='commit' and r.get('required')]
    done=sum(1 for r in children if r['implemented'])
    nav,main,foot=layout(root,title,f'{done} von {len(children)} W/R/C-Teilaufgaben erledigt')
    node(nav,'h2','Inhalt',id='nav-title');menu=node(nav,'ol')
    link(node(nav,'p'),'Produktspezifikation','ShardPacer.html')
    request_records={r['id']:r for r in records.values() if r['artifact_type']=='requirement'}
    maps={f: '#'+short_anchor(r['display_id']) for f,r in request_records.items()}
    maps.update({f:'#'+short_anchor(r['display_id']) for f,r in records.items() if r['artifact_type']=='test'})
    def phase_id(r):
        return ('schritt-'+r['display_id']) if r.get('entry_kind')=='step' else ('phase-'+short_anchor(r['display_id']))
    def href(path):
        stem=Path(path).stem
        if stem in maps:return maps[stem]
        if stem in byid:return '#'+phase_id(byid[stem])
        if path.startswith('../issues/') or path.startswith('../decisions/'):return '../spec/'+path[3:]
        if 'quellen/SPECIFICATION' in path:return 'ShardPacer.html'
        if path.startswith('../../../'):return path[3:]
        raise ValueError(f'Unbekannter Planverweis {path}')
    def inline(el,s):
        pat=r'\[([^\]]+)\]\(([^\s)]+)\)|\*\*(.+?)\*\*|`([^`]+)`'
        prior=None;end=0
        for match in re.finditer(pat,s):
            t=s[end:match.start()]
            if prior is None:el.text=(el.text or '')+t
            else:prior.tail=t
            if match[1]:prior=link(el,match[1],href(match[2]))
            elif match[3]:prior=node(el,'strong',match[3])
            else:prior=node(el,'code',match[4])
            end=match.end()
        if prior is None:el.text=(el.text or '')+s[end:]
        else:prior.tail=s[end:]
    owners={}
    containers={}
    for entry in data['records']:
        label=entry['display_id'];kind=entry.get('entry_kind')
        if kind is None:
            box=node(main,'section',id='vorgehen');node(box,'h2','Ziel und Vorgehen')
        elif kind=='step':
            box=node(main,'section',id=phase_id(entry));node(box,'h2',label+' · '+entry['title'])
            link(node(menu,'li'),label+' · '+entry['title'],'#'+phase_id(entry))
        else:
            box=node(containers[entry['parent_id']],'section',id=phase_id(entry),**{'class':'phase','data-phase':label})
            heading=node(box,'h3',label+' · '+entry['title'])
            node(heading,'span','Erledigt' if entry['implemented'] else 'Offen',**{'class':'state'})
        containers[entry['id']]=box
        for paragraph in entry['description'].strip().split('\n\n'):
            if paragraph.strip():inline(node(box,'p'),paragraph.strip())
        if entry.get('prerequisites'):
            par=node(box,'p',**{'class':'trace'});par.text='Benötigt '
            deps=[byid[v['entry_id']] for v in entry['prerequisites']]
            links(par,[(r['display_id'],'#'+phase_id(r)) for r in deps])
        if entry.get('phase')=='R':
            for n in re.findall(r'\[(AK-\d+)\]',entry['description']):
                if n in owners: raise ValueError('Mehrfache R-Zuordnung für '+n)
                owners[n]=entry
    registry=node(main,'section',id='anforderungen')
    node(registry,'h2','Anforderungen')
    link(node(menu,'li'),'Anforderungen','#anforderungen')
    families=defaultdict(list)
    for r in sorted(request_records.values(),key=lambda v:v['display_id']):
        group=next(records[e['target']]['title'] for e in r['relations'] if e['type']=='refines' and records[e['target']]['artifact_type']=='capability')
        families[group].append(r)
    step_for={b['requirement_id']:step for step in byid.values() if step.get('entry_kind')=='step' for b in step['requirement_bindings']}
    for group,items in families.items():
        section=node(registry,'section')
        node(section,'h3',group)
        for r in items:
            k=r['display_id'];entry=node(section,'article',id=short_anchor(k), **{'class':'requirement'})
            node(entry,'h4',k+' · '+r['title']);node(entry,'p',r['statement'])
            trace=node(entry,'p', **{'class':'trace'})
            step=step_for[r['id']]
            dest=[('Spezifikation','ShardPacer.html#'+short_anchor(k)),('Schritt '+step['display_id'],'#'+phase_id(step))]
            for e in r['relations']:
                if e['type']=='verified_by':
                    ak=records[e['target']]['display_id'];dest.append((ak,'#'+short_anchor(ak)))
            links(trace,dest)
    appendix=node(main,'section',id='abnahmekriterien');node(appendix,'h2','Abnahmekriterien und verantwortliche Schritte')
    link(node(menu,'li'),'Abnahmekriterien','#abnahmekriterien')
    for test in sorted((r for r in records.values() if r['artifact_type']=='test'),key=lambda x:x['display_id']):
        k=test['display_id'];s=node(appendix,'section',id=short_anchor(k));node(s,'h3',test['title']);node(s,'p',test['oracle'])
        par=node(s,'p',**{'class':'trace'});par.text='Verantwortlich ';link(par,owners[k]['display_id'],'#'+phase_id(owners[k]))
        sources=[r['display_id'] for r in request_records.values() if any(e['type']=='verified_by' and e['target']==test['id'] for e in r['relations'])]
        par=node(s,'p',**{'class':'trace'});par.text='Anforderungen '
        links(par,[(v,'ShardPacer.html#'+short_anchor(v)) for v in sorted(sources)])
    for el in main.iter():
        if el.tag in ('section','article') and el.get('id'):
            heading=next((c for c in el if re.fullmatch('h[1-6]',c.tag)),None)
            if heading is not None:
                title_id=el.get('id')+'-titel'
                heading.set('id',title_id)
                el.set('aria-labelledby',title_id)
    node(foot,'p','SpecRoad-Planquelle · SHA-256 '+data['source_sha256'],**{'class':'meta'})
    return root


def write_page(root, path):
    path.write_bytes(b'<!doctype html>\n'+ET.tostring(root, encoding='utf-8',method='html')+b'\n')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('dokumentexport',type=Path,help='HTML aus specroad render')
    parser.add_argument('planexport',type=Path,help='JSON aus specroad render --plan')
    args=parser.parse_args()
    project=Path(__file__).resolve().parent
    records={p.stem:json.loads(p.read_bytes()) for p in (project/'spec').glob('*/*.json')}
    data=json.loads(args.planexport.read_bytes())
    if sha256((project/data['source']).read_bytes()).hexdigest()!=data['source_sha256']:
        raise ValueError('Planexport und native Planquelle unterscheiden sich')
    document=document_view(Page(args.dokumentexport.read_text()).root,records,data)
    # Links aus älteren ShardPacer-Lesefassungen behalten beim Präfixwechsel ihr Sprungziel.
    archive=project/'historie/ShardPacer-SR-r5.tar.gz'
    with tarfile.open(archive,'r:gz') as old:
        old_targets={native_anchor(Path(member.name).stem) for member in old if member.isfile() and re.fullmatch(r'ShardPacer/specroad/spec/[^/]+/SR-[^/]+\.json',member.name)}
    main_el=document.find('.//main')
    for parent in list(main_el.iter()):
        for marker in list(parent):
            encoded=marker.get('id','')
            if encoded.startswith('artifact-53502d') and encoded.replace('artifact-53502d','artifact-53522d',1) in old_targets:
                alias=ET.Element('a',{'id':encoded.replace('artifact-53502d','artifact-53522d',1)})
                parent.insert(list(parent).index(marker),alias)
    dest=project/'generated'
    write_page(document,dest/'ShardPacer.html')
    write_page(plan_view(records,data),dest/'ShardPacer-Implementierungsplan.html')


if __name__=='__main__':
    main()
