# The film from beginning to end. One entry is one picture and what is said to it.
#   Cuts     scene, from second, seconds, and a factor above 1 to run it faster
#   View     the part of the monitor: width:height:x:y, always 16:9
#   Title    the line at the top
#   Say, De  what the figure says, in the parts of the subtitles; De is the German subtitle
#   How      how it sounds
#   Does     gestures of the figure that speaks, with the second they start at
#   Alone    the figure that speaks makes room
$near = '1024:576:880:464'; $menu = '1024:576:740:464'; $wide = '1920:1080:0:0'
$lively = 'playful, lively'; $friendly = 'cheerful, friendly'; $excited = 'excited, energetic'
# For the README and the website only.
$extra = , @{ Name = 'sit'; Cuts = , @('sit', 6.6, 4.6); View = '1280:720:640:200'; Title = 'Sits on your title bars' }
$story = @(
    @{ Name = 'intro'; Seconds = 4.8; Does = 0.45, 'wave'; How = 'cheerful, energetic'
        Card = @('Nudgeling', 130, 'white', 610), @('A 3D companion that lives on your windows', 48, '0xb8f3f0', 790)
        Say = "Hi there! I'm Snowwhite,", 'and I live on your desktop!'; De = 'Hallo! Ich bin Snowwhite', 'und ich wohne auf deinem Desktop!' }
    @{ Name = 'push'; Cuts = , @('push', 0.4, 6.4); View = $wide; Title = 'She really moves your windows'; Does = 0.4, 'point_right'; How = $lively
        Say = 'I really do move your windows.', 'Only if you let me, of course!'; De = 'Ich verschiebe wirklich deine Fenster.', 'Natürlich nur, wenn du mich lässt!' }
    @{ Name = 'title'; Cuts = @('title', 1.2, 3.8, 1.5), @('title', 5.7, 1.4), @('title', 7.65, 1.7); View = '1440:810:480:250'; Title = 'Comes when you click a title bar'; Does = 3.4, 'nod'; How = $lively
        Say = , 'Click a title bar, and I hop right up.'; De = , 'Klick auf eine Titelleiste und schon hüpfe ich hinauf.' }
    @{ Name = 'ride'; Cuts = , @('ride', 0.8, 5); View = '1440:810:480:250'; Title = 'Rides along when you drag a window'; Does = 0.3, 'point_right'; How = $excited
        Say = , 'Drag the window, and I ride along!'; De = , 'Zieh das Fenster und ich fahre mit!' }
    @{ Name = 'belly'; Cuts = , @('belly', 2.2, 5.6); View = '1280:720:640:180'; Title = 'Makes herself comfortable'; Does = 3.6, 'stretch'; How = 'relaxed, happy'; Face = 'relaxed'
        Say = 'Comfy up here!', 'I could lie around like this all day.'; De = 'Schön gemütlich hier oben!', 'So könnte ich den ganzen Tag liegen.' }
    @{ Name = 'rope'; Cuts = @('rope', 9.8, 1.8), @('rope', 11.8, 5.4); View = '1600:900:320:140'; Title = 'Hammers in a hook and abseils'; Does = 0.3, 'shrug', 4.6, 'point_right'; How = $lively
        Say = 'No stairs? No problem!', 'I hammer in a hook, and climb down on a rope.'; De = 'Keine Treppe? Kein Problem!', 'Ich schlage einen Haken ein und seile mich ab.' }
    @{ Name = 'peek'; Cuts = , @('peek', 3.4, 5.4); View = '1024:576:820:220'; Title = 'Peeks over the top'; Does = 2, 'point_right'; How = 'playful, a little secretive'
        Say = , 'Sometimes I hide behind a window, and peek over the top.'; De = , 'Manchmal verstecke ich mich hinter einem Fenster und schaue oben drüber.' }
    @{ Name = 'pet'; Cuts = , @('pet', 1.2, 4.8); View = $near; Title = 'Enjoys a head pat'; Does = 0.3, 'heart'; How = 'happy, warm'; Face = 'relaxed'
        Say = 'Mmm, that feels nice.', 'Please, do go on!'; De = 'Mmh, das tut gut.', 'Bitte mach weiter!' }
    @{ Name = 'wave'; Cuts = , @('wave', 0.8, 5.6); View = $near; Title = 'Catches your mouse pointer'; Does = 3.6, 'clap'; How = $lively
        Say = 'Wave your mouse in front of my face,', 'and I try to catch it!'; De = 'Wackel mit der Maus vor meinem Gesicht', 'und ich versuche sie zu fangen!' }
    @{ Name = 'firefly'; Cuts = @('firefly', 0.9, 1.3), @('firefly', 5.5, 3.3); View = '1280:720:560:340'; Title = 'Chases fireflies'; Does = 2.6, 'cheer'; How = $excited
        Say = 'Ooh, a firefly!', 'Wait for me! Got you!'; De = 'Oh, ein Glühwürmchen!', 'Warte auf mich! Hab dich!' }
    @{ Name = 'chat'; Cuts = @('chat', 1.6, 6.2, 1.5), @('chat', 7.8, 5.4); View = $menu; Title = 'Chat with a language model on your own PC'; Does = 0.3, 'wave', 6, 'nod'; How = $friendly
        Say = 'You can talk to me, too!', 'If you like, my language model runs right here, on your own computer.'; De = 'Du kannst auch mit mir reden!', 'Wenn du magst, läuft mein Sprachmodell direkt hier auf deinem Computer.' }
    @{ Name = 'wheel'; Cuts = , @('wheel', 0.9, 6.6); View = $near; Title = 'A wheel with everything she can do'; Does = 0.4, 'point_right'; How = $friendly
        Say = 'Click me with the middle mouse button,', 'and a little wheel opens.'; De = 'Klick mich mit der mittleren Maustaste an', 'und ein kleines Rad geht auf.' }
    @{ Name = 'feed'; Cuts = @('feed', 3.2, 2.6), @('feed', 5.8, 5); View = $menu; Title = 'Snacks, needs and a mood of her own'; Does = 0.3, 'cheer', 5, 'touch_belly'; How = $lively
        Say = 'A piece of cake? For me?', 'I have needs and moods of my own, you know!'; De = 'Ein Stück Kuchen? Für mich?', 'Weißt du, ich habe eigene Bedürfnisse und Launen!' }
    @{ Name = 'rps'; Cuts = , @('rps', 10.8, 7.8, 1.2); View = '1280:720:640:360'; Title = 'Play rock, paper, scissors'; Does = 0.4, 'raise_right_arm', 4.4, 'think'; How = $lively
        Say = 'How about rock, paper, scissors?', 'I never cheat. Promise!'; De = 'Wie wäre es mit Schere, Stein, Papier?', 'Ich schummle nie. Versprochen!' }
    @{ Name = 'charades'; Cuts = , @('charades', 10, 12, 1.65); View = $menu; Title = 'Or charades'; Does = 0.4, 'fan'; How = $lively
        Say = 'We can play charades, too!', 'I show you something, and you guess what it is.'; De = 'Wir können auch Scharade spielen!', 'Ich spiele dir etwas vor und du errätst, was es ist.' }
    @{ Name = 'laptop'; Cuts = , @('laptop', 0.8, 5.6); View = $near; Title = 'Works along while you work'; Does = 3.6, 'stretch'; How = $friendly
        Say = , 'When you work, I get out my laptop, and work along.'; De = , 'Wenn du arbeitest, hole ich meinen Laptop raus und arbeite mit.' }
    @{ Name = 'note'; Cuts = , @('note', 2.8, 5.6); View = $near; Title = 'Reminders, timers and to-do lists'; Does = 0.4, 'point_right'; How = $friendly
        Say = 'I remind you of things, too.', 'Even of your tea!'; De = 'Ich erinnere dich auch an alles Mögliche.', 'Sogar an deinen Tee!' }
    @{ Name = 'weather'; Cuts = @('weather', 1.4, 4), @('weather', 8.2, 2.8); View = $near; Title = 'Notices the weather'; Does = 0.4, 'look_up'; How = $friendly
        Say = 'When it rains, I put up my umbrella.', 'And when it is hot, I get out my fan.'; De = 'Wenn es regnet, spanne ich meinen Schirm auf.', 'Und wenn es heiß ist, hole ich meinen Fächer raus.' }
    @{ Name = 'fish'; Cuts = , @('fish', 7, 5); View = '1280:720:640:180'; Title = 'Goes fishing on your browser'; Does = 3.4, 'shrug'; How = $lively
        Say = , 'Sometimes I go fishing, on your browser!'; De = , 'Manchmal gehe ich auf deinem Browser angeln!' }
    @{ Name = 'sulk'; Cuts = @('sulk', 1, 4), @('sulk', 6.4, 3.4); View = $near; Title = 'Sulks if you are mean'; Does = 0.4, 'hands_on_hips', 5, 'nod'; How = 'a little offended, playful'
        Say = 'Be nice to me, though!', "If you're mean, I sulk, until you say sorry."; De = 'Aber sei nett zu mir!', 'Wenn du gemein bist, schmolle ich, bis du dich entschuldigst.' }
    @{ Name = 'dance'; Cuts = , @('dance', 0.8, 5.8); View = $near; Title = 'Dances for you'; Does = 3.6, 'clap'; How = $excited
        Say = 'Ask me to dance, and I dance!', 'Just look at those moves!'; De = 'Bitte mich zu tanzen und ich tanze!', 'Schau dir nur diese Moves an!' }
    @{ Name = 'wardrobe'; Cuts = , @('wardrobe', 6.2, 7.4); View = $menu; Title = 'Has a wardrobe'; Does = 0.3, 'point_right', 5.4, 'clap'; How = $friendly
        Say = 'Wings off, wings on.', 'Open my wardrobe, and choose what I wear.'; De = 'Flügel ab, Flügel dran.', 'Öffne meine Garderobe und such aus, was ich trage.' }
    @{ Name = 'size'; Cuts = , @('size', 7.4, 12, 1.4); View = '1280:720:600:330'; Title = 'As small or as big as you like'; Does = 0.4, 'crouch', 4.4, 'raise_arms'; How = $lively
        Say = 'Too big? Too small?', 'You choose my size, from tiny to really tall!'; De = 'Zu groß? Zu klein?', 'Du bestimmst meine Größe, von winzig bis richtig groß!' }
    @{ Name = 'friend'; Cuts = @('friend', 23.2, 6.8, 1.5), @('friend', 30, 6); View = $near; Title = 'Invites friends over'; Does = 0.3, 'cheer', 4, 'point_right'; How = 'cheerful, warm'
        Say = 'I can even invite friends over!', 'This is Finn. We say hello,', 'and spend some time together.'; De = 'Ich kann sogar Freunde einladen!', 'Das ist Finn. Wir begrüßen uns', 'und verbringen etwas Zeit zusammen.' }
    @{ Name = 'figure'; Cuts = @('figure', 6.6, 3.4), @('figure', 10.8, 3); View = $menu; Title = 'Or choose another companion'; Does = 0.4, 'shrug'; How = $friendly
        Say = 'Or choose another companion.', 'Leo, show them what you can do!'; De = 'Oder such dir einen anderen Begleiter aus.', 'Leo, zeig mal, was du kannst!' }
    @{ Name = 'acrobatics'; Cuts = @('acrobatics', 0.7, 2.8), @('acrobatics', 5.8, 4, 1.2), @('acrobatics', 12.3, 3); View = $menu; Title = 'Five companions, or import your own'; Does = 1.2, 'clap', 5.4, 'cheer'; How = $excited; After = 2.6; Face = 'surprised'
        Say = 'Wow! A flip, a cartwheel,', 'and even a handstand!'; De = 'Wow! Ein Salto, ein Rad', 'und sogar ein Handstand!' }
    @{ Name = 'corner'; Cuts = , @('corner', 4, 8); View = $wide; Title = 'Sometimes only her head looks in'; Does = @(); How = 'playful, a little secretive'; After = 1.4; Alone = $true
        Say = 'And sometimes, only my head looks in.', 'Peekaboo!'; De = 'Und manchmal schaut nur mein Kopf herein.', 'Kuckuck!' }
    @{ Name = 'outro'; Seconds = 6; Does = 0.7, 'bow', 3.6, 'wave'; How = 'cheerful, energetic'; After = 0.7
        Card = @('Nudgeling', 130, 'white', 610), @('Free and open source, for Windows', 48, '0xb8f3f0', 790), @('github.com/SnowwhiteOakheart/Nudgeling', 38, '0xcfc6f5', 880)
        Say = 'Nudgeling is free, and open source.', 'See you on your desktop!'; De = 'Nudgeling ist kostenlos und quelloffen.', 'Wir sehen uns auf deinem Desktop!' }
)
