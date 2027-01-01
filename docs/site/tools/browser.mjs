import {spawn} from 'node:child_process'
import {setTimeout as delay} from 'node:timers/promises'
import {chromium,expect} from '@playwright/test'
import {site,json} from './common.mjs'
import {mkdirSync} from 'node:fs'

const port=4279
const base='http://127.0.0.1:'+port+'/VirtualLife/'
const server=spawn(process.execPath,['node_modules/vitepress/bin/vitepress.js','preview','--port',String(port),'--strictPort','--host','127.0.0.1'],{cwd:site,stdio:'inherit'})
const errors=[]
const count=json(site+'data/inventory.json').length
const editions=json(site+'data/editions.json')
let browser
try {
  for(let attempt=0;attempt<50;attempt++){
    if(server.exitCode!==null)throw new Error('preview failed')
    if(await fetch(base).then(r=>r.ok).catch(()=>false))break
    await delay(200)
  }
  mkdirSync('output/handbook',{recursive:true})
  browser=await chromium.launch()
  for(const [width,height] of [[1487,1058],[390,844]]){
    const page=await browser.newPage({viewport:{width,height},locale:'zh-CN'})
    page.on('response',r=>{if(r.status()>=400)errors.push(r.status()+' '+r.url())})
    page.on('pageerror',e=>errors.push(String(e)))
    page.on('console',e=>{if(e.type()==='error')errors.push(e.text())})
    page.setDefaultTimeout(10000)
    async function shot(name){
      await page.evaluate(()=>document.fonts.ready)
      await page.screenshot({path:'output/handbook/'+name+'-'+width+'.png',animations:'disabled'})
      expect(await page.evaluate(()=>document.documentElement.scrollWidth),name).toBeLessThanOrEqual(width+1)
    }
    await page.goto(base,{waitUntil:'networkidle'})
    await shot('home')
    await page.locator('.hero .primary').click()
    await page.waitForURL(base+'guide/')
    await expect(page.locator('h1')).toContainText('原版游戏说明书')
    await page.goto(base+'guide/gametools1.html',{waitUntil:'networkidle'})
    await shot('guide')
    await expect(page.locator('.manual-text')).toContainText('亮银甲')
    await page.locator('.manual-text img').first().click()
    await expect(page.locator('dialog')).toBeVisible()
    await page.keyboard.press('Escape')
    if(width>700){
      await page.locator('.DocSearch-Button').first().click()
      await page.locator('input[type="search"]:visible').first().fill('亮银甲')
      await expect(page.locator('a[href*="vad02.html"]:visible').first()).toBeVisible({timeout:8000})
      await page.keyboard.press('Escape')
    }
    await page.goto(base+'gallery/',{waitUntil:'networkidle'})
    await expect(page.locator('.entry')).toHaveCount(count)
    await shot('gallery')
    await page.getByLabel('制作状态').selectOption({label:'有八视图'})
    await expect(page.locator('.entry')).toHaveCount(Object.keys(editions).length)
    await page.getByLabel('制作状态').selectOption({label:'全部状态'})
    await page.getByRole('button',{name:'建筑与地标'}).click()
    await expect(page.locator('.entry')).toHaveCount(18)
    await page.getByRole('button',{name:'全部',exact:true}).click()
    await expect(page.locator('.entry')).toHaveCount(count)
    const query=page.getByLabel('查找资源')
    await query.fill('M27')
    await expect(page.locator('.entry')).toHaveCount(1)
    await page.reload({waitUntil:'networkidle'})
    await expect(page.locator('.entry')).toHaveCount(1)
    await page.locator('.entry').first().click()
    await expect(page.locator('main h1')).toHaveText('男学生')
    if(editions.m27){
      await page.getByRole('button',{name:'顶视图'}).click()
      await expect(page.locator('.viewer img')).toHaveAttribute('src',/top.webp/)
      await page.getByRole('button',{name:'八视图汇总'}).click()
      await expect(page.locator('.viewer img')).toHaveAttribute('src',/overview.webp/)
      await expect(page.locator('a[download]')).toHaveAttribute('download','m27-overview.webp')
      await shot('m27')
    }
    await page.goto(base+'artwork/',{waitUntil:'networkidle'})
    await expect(page.locator('.showcase img')).toHaveCount(20)
    await shot('archive')
    await page.close()
    console.log(width+'px OK')
  }
  expect(errors).toEqual([])
}finally{
  await browser?.close()
  server.kill()
}
