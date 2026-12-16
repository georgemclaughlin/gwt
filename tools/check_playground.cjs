// Optional end-to-end check with Playwright. Serve only repository assets in memory.
const {chromium} = require('playwright');
const assert = require('node:assert/strict');
const path = require('node:path');

async function exercise(browser, width) {
  const page = await browser.newPage({viewport:{width,height:850}});
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') console.error(message.text()); });
  page.setDefaultTimeout(8000);
  await page.route('**/*', route => {
    const url = new URL(route.request().url());
    if (url.protocol === 'file:' && url.href === process.argv[2]) return route.continue();
    if (url.origin !== 'https://test.invalid' || !url.pathname.startsWith('/gwt/')) return route.abort();
    return route.fulfill({path:path.join(__dirname,'../docs',url.pathname.slice(5))});
  });
  await page.goto(process.argv[2] || 'https://test.invalid/gwt/playground.html');
  const wait = (id,text) => page.locator('#'+id).filter({hasText:text}).waitFor({state:'attached'});
  const ready = async () => {
    await page.locator('#results').waitFor({state:'visible'});
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth),width);
  };
  try {
    await ready();
    await wait('coverage','2 of 10');
    await wait('test-count','13 of 13');
    await page.context().setOffline(true);
    await page.click('#diff');
    await wait('counts','13 added');
    await wait('counts','4 removed');
    assert.ok(await page.locator('.gap').count());
    await page.check('#all-lines');
    assert.equal(await page.locator('.gap').count(),0);
    await page.uncheck('#all-lines');
    await page.locator('.diff-line.removed').first().click();
    assert.equal(await page.locator('#source').isEditable(),false);
    const original = await page.inputValue('#source');
    await page.click('#diff');
    await page.locator('.diff-line.added').first().click();
    const selected = await page.locator('#source').evaluate(el => el.value.slice(el.selectionStart,el.selectionEnd));
    assert.ok(selected.includes('<= 1500'));
    const initial = await page.inputValue('#source');
    await page.fill('#source',original);
    await page.click('#diff');
    await wait('changes','identical');
    await page.click('#draft');
    await page.fill('#source',initial + '<img src=x onerror=alert(1)>');
    await page.click('#diff');
    assert.equal(await page.locator('#changes img').count(),0);
    await wait('changes','<img src=x');
    await page.click('#reset');
    await ready();
    await page.locator('#changes').waitFor({state:'visible'});
    await page.click('#original');
    assert.equal(await page.locator('#source').isEditable(),false);
    await page.locator('#trace button').first().click();
    assert.equal(await page.locator('#source').isEditable(),true);
    await page.getByText('Zero weight',{exact:true}).click();
    await ready();
    await wait('change','Request error');
    await page.selectOption('#policy','refunds');
    await ready();
    await wait('coverage','1 of 50');
    await wait('after','refund');
    const draft = await page.inputValue('#source');
    await page.fill('#source',draft.replace('<= 45','<= 44'));
    await page.press('#source','Control+Enter');
    await ready();
    await wait('after','deny');
    await wait('scenarios','Failed');
    await page.fill('#input','{');
    await page.click('#run');
    await wait('status','Check the input JSON');
    await page.click('#reset');
    await ready();
    await page.click('#coverage');
    await page.locator('#regions button').first().click();
    await ready();
    await page.fill('#source','BROKEN');
    await page.click('#run');
    await wait('status','Line 1');
    await page.click('#reset');
    await ready();
    await page.click('#diff');
    await page.selectOption('#policy','pricing');
    await wait('changes','RETURN 0.15');
    await page.click('#draft');
    await ready();
    await wait('scope','88 orders');
    await wait('coverage','12 of 88 bounded inputs changed');
    await wait('before','36');
    await wait('after','34');
    await page.getByText('One cent below',{exact:true}).click();
    await ready();
    await wait('change','Unchanged');
    await wait('after','35.982');
    await page.getByText('At threshold',{exact:true}).click();
    await ready();
    const pricing = await page.inputValue('#source');
    await page.fill('#source',pricing.replace('>= 20.0','>= 20.01'));
    await page.click('#run');
    await ready();
    await wait('coverage','10 of 88 bounded inputs changed');
    await wait('after','36');
    await wait('scenarios','Failed');
    assert.deepEqual(errors,[]);
    console.log(width + 'px passed');
  } catch (error) {
    console.error(errors,await page.locator('body').innerText());
    throw error;
  } finally { await page.close(); }
}

(async () => {
  const browser = await chromium.launch();
  try { for (const width of [1366,390]) await exercise(browser,width); }
  finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
