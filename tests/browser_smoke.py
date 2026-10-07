"""CI-only browser acceptance against the running synthetic read-only Hub.
Artifacts contain synthetic fixtures only; no user credentials, model or production data.
"""
import json
from pathlib import Path
import subprocess
import sys
import time
import urllib.request
from playwright.sync_api import sync_playwright, expect

ROOT=Path(__file__).resolve().parents[1]
OUTPUT=ROOT/'browser-evidence'


def main():
    OUTPUT.mkdir(exist_ok=True)
    process=subprocess.Popen([sys.executable,'-m','hub.demo','--port','8091'],cwd=ROOT,
                             stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    try:
        ready=False
        for _ in range(100):
            if process.poll() is not None:raise RuntimeError('Demo server exited before browser acceptance')
            try:
                with urllib.request.urlopen('http://127.0.0.1:8091/healthz',timeout=1):ready=True;break
            except OSError:time.sleep(.1)
        if not ready:raise RuntimeError('Demo server readiness timeout')
        results=[]
        with sync_playwright() as playwright:
            browser=playwright.chromium.launch()
            for viewport in [{'width':1280,'height':900},{'width':390,'height':844}]:
                context=browser.new_context(viewport=viewport,locale='vi-VN')
                page=context.new_page();errors=[];page.on('pageerror',lambda error:errors.append(str(error)))
                page.goto('http://127.0.0.1:8091/',wait_until='load')
                expect(page.get_by_role('heading',name='Tổng quan',exact=True)).to_be_visible()
                expect(page.get_by_text('DEMO · Dữ liệu mô phỏng',exact=False)).to_be_visible()
                page.screenshot(path=str(OUTPUT/('hub-overview-'+str(viewport['width'])+'.png')),full_page=True)
                page.get_by_role('button',name='BA / SA / QA-AI',exact=True).click()
                expect(page.get_by_role('heading',name='BA / SA / QA-AI',exact=True)).to_be_visible()
                expect(page.get_by_role('button',name='Xem contract/evidence')).to_have_count(3)
                page.get_by_role('button',name='Xem contract/evidence').first.click()
                expect(page.get_by_role('dialog')).to_be_visible()
                expect(page.get_by_label('Run snapshot')).to_have_value(__import__('re').compile('BA-AI|SA-AI|QA-AI'))
                page.keyboard.press('Escape');expect(page.get_by_role('dialog')).not_to_be_visible()
                page.screenshot(path=str(OUTPUT/('hub-roles-'+str(viewport['width'])+'.png')),full_page=True)
                page.get_by_role('button',name='Tìm kiếm tri thức',exact=True).click()
                page.get_by_label('Artifact ID hoặc từ khóa').fill('DEMO-REQ-001')
                page.get_by_role('button',name='Tìm kiếm',exact=True).click()
                expect(page.locator('#knowledge-results')).to_contain_text('DEMO-REQ-001')
                page.get_by_role('button',name='Công việc',exact=True).click()
                page.get_by_role('button',name='Ngăn duplicate charge khi retry',exact=True).click()
                expect(page.get_by_role('heading',name='Tiến trình workflow')).to_be_visible()
                expect(page.locator('#content')).to_contain_text('Blocked')
                page.get_by_role('button',name='Context dành cho người',exact=True).click()
                expect(page.get_by_label('Context snapshot')).to_have_value(__import__('re').compile('DEMO-REQ-001'))
                page.keyboard.press('Escape')
                page.screenshot(path=str(OUTPUT/('hub-task-'+str(viewport['width'])+'.png')),full_page=True)
                for name in ['Tri thức & context','Thành viên','Technical debt','Release & tracing','Maintenance','Processes & skills','CI & governance']:
                    page.get_by_role('button',name=name,exact=True).click()
                    expect(page.get_by_role('heading',name=name,exact=True)).to_be_visible()
                page.evaluate((ROOT/'.ci-axe/node_modules/axe-core/axe.min.js').read_text())
                accessibility=page.evaluate("async()=>await axe.run(document,{runOnly:{type:'tag',values:['wcag2a','wcag2aa','wcag21a','wcag21aa']}})")
                assert not accessibility['violations'],json.dumps(accessibility['violations'])
                assert not errors,errors
                assert page.evaluate('document.documentElement.scrollWidth <= window.innerWidth'), 'Uncontained horizontal overflow'
                results.append({'viewport':viewport,'navigation':'Pass','task_context':'Pass','role_details':'Pass',
                                'search':'Pass','keyboard_escape':'Pass','wcag_automated_violations':0,'page_errors':errors})
                context.close()
            offline=browser.new_page()
            offline.goto((ROOT/'docs/hub-demo.html').as_uri())
            expect(offline.get_by_role('heading',name='Tổng quan',exact=True)).to_be_visible()
            offline.get_by_role('button',name='Tìm kiếm tri thức',exact=True).click()
            offline.get_by_label('Artifact ID hoặc từ khóa').fill('DEMO-REQ-001')
            offline.get_by_role('button',name='Tìm kiếm',exact=True).click()
            expect(offline.locator('#knowledge-results')).to_contain_text('DEMO-REQ-001')
            results.append({'scope':'offline synthetic snapshot','bootstrap':'Pass','approved_search':'Pass'})
            browser.close()
        (OUTPUT/'results.json').write_text(json.dumps({'scope':'synthetic read-only demo; automated browser/WCAG checks, not full manual accessibility acceptance','results':results},indent=2))
        print(json.dumps(results))
    finally:
        process.terminate()
        try:process.wait(timeout=5)
        except subprocess.TimeoutExpired:process.kill();process.wait()


if __name__=='__main__':main()
