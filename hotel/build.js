const result=await Bun.build({entrypoints:['./main.js'],minify:true,format:'iife'})
if(!result.success)throw result.logs
const js=await result.outputs[0].text()
const license=await Bun.file('node_modules/three/LICENSE').text()
await Bun.write('index.html',(await Bun.file('shell.html').text()).replace('<!--game-->',()=>'<script>/*'+license+'*/\n'+js.replaceAll('</script','<\\/script')+'</script>'))
